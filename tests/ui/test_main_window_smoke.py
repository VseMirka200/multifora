import json
import os
import sys
import tempfile
import unittest
from itertools import pairwise
from pathlib import Path
from unittest.mock import Mock, patch
from uuid import uuid4

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from PySide6.QtCore import QAbstractAnimation, QEventLoop, QPoint, QProcess, Qt, QTimer
from PySide6.QtTest import QTest
from PySide6.QtWidgets import (
    QApplication,
    QDialog,
    QFrame,
    QLabel,
    QListWidget,
    QMessageBox,
    QPlainTextEdit,
    QPushButton,
    QScrollArea,
    QSizePolicy,
    QStyle,
    QStyleOptionButton,
)

from app.config.app_identity import APP_VERSION, DOCUMENTATION_URL, GUIDE_URL
from app.domain.file_models import FileItem
from app.domain.operation_requests import CompressionRequest
from app.domain.rename_templates import CUSTOM_RENAME_RULE, RENAME_RULES
from app.infrastructure.ipc_server import LocalFileServer
from app.integrations.craft.install import CraftError, EngineRelease
from app.integrations.craft.releases import ReleaseRateLimitError
from app.ui.settings.bindings import _collect_settings_data
from app.ui.settings.engines import CraftSettings
from app.ui.theme.control_styles import (
    ACTION_BUTTON_HEIGHT,
    DIALOG_MARGINS,
    FIELD_HEIGHT,
    MAIN_BUTTON_HEIGHT,
    SPACE_MD,
    TAB_BAR_HEIGHT,
    build_operations_tab_bar_style,
    build_standard_button_style,
)
from app.ui.theme.palette import standard_palette
from app.ui.theme.typography import BODY_PX
from app.ui.widgets.menus import ScrollableFilterMenu
from app.ui.widgets.workspace import FILE_SCROLL_BUTTON_SIZE
from app.ui.window.main import MultiforaMainWindow


class MainWindowSmokeTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.app = QApplication.instance() or QApplication([])
        cls.update_check_patcher = patch.object(MultiforaMainWindow, "check_updates_on_startup", return_value=None)
        cls.update_check_patcher.start()

    @classmethod
    def tearDownClass(cls):
        cls.update_check_patcher.stop()

    def test_local_file_server_receives_paths_from_existing_client(self):
        token = uuid4().hex
        with (
            tempfile.TemporaryDirectory() as folder,
            patch("app.infrastructure.ipc_server._load_ipc_token", return_value=token),
        ):
            path = os.path.join(folder, "sample file.pdf")
            with open(path, "wb") as stream:
                stream.write(b"sample")
            log = Mock()
            server = LocalFileServer(log)
            received = []
            loop = QEventLoop()
            server.files_received.connect(received.append)
            server.files_received.connect(loop.quit)
            server.start()
            client = QProcess()
            client.start(
                sys.executable,
                [
                    "-c",
                    (
                        "import sys; from app.infrastructure import app_ipc; "
                        "app_ipc._load_ipc_token = lambda: sys.argv[1]; "
                        "sys.exit(not app_ipc.send_files_to_running_instance([sys.argv[2]], retries=1))"
                    ),
                    token,
                    path,
                ],
            )
            try:
                QTimer.singleShot(3000, loop, loop.quit)
                loop.exec()
                self.assertEqual(received, [[path]], log.call_args_list)
                self.assertTrue(client.state() == QProcess.ProcessState.NotRunning or client.waitForFinished(2000))
                self.assertEqual(client.exitCode(), 0, bytes(client.readAllStandardError()))
            finally:
                if client.state() != QProcess.ProcessState.NotRunning:
                    client.kill()
                    client.waitForFinished(2000)
                server.close()

    def test_craft_settings_check_and_update(self):
        cli = Path("gridcraft-cli.exe")
        release = EngineRelease(
            "https://github.com/storytold/gridcraft/releases/download/v0.20.0/gridcraft-0.20.0-windows-x64-portable.zip",
            100,
            "a" * 64,
        )
        wordcraft = EngineRelease(
            "https://github.com/storytold/wordcraft/releases/download/v0.19.1/wordcraft-0.19.1-windows-x64-portable.zip",
            100,
            "b" * 64,
        )
        versions = {"gridcraft": "0.19.1"}
        bridge = Mock()
        bridge.root = Path("engines")
        bridge.inspect_installation.side_effect = lambda key: (cli, versions[key]) if key in versions else (None, None)
        bridge.install_release.side_effect = lambda key, *_args, **_kwargs: versions.update({key: "0.20.0"})

        def fetch(engine):
            if engine == "gridcraft":
                return release
            if engine == "wordcraft":
                return wordcraft
            raise CraftError("GitHub недоступен")

        with (
            patch("app.ui.settings.engines.bridge", bridge),
            patch("app.ui.settings.engines.fetch_latest_release", side_effect=fetch) as check_release,
        ):
            widget = CraftSettings()
            try:
                widget.show()
                widget._future.result(timeout=5)
                widget._poll()
                self.assertEqual(widget._labels["gridcraft"].text(), "0.19.1")
                self.assertIn("Не установлен", widget._labels["pdfcraft"].text())
                self.assertTrue(widget.feedback.isHidden())
                self.assertTrue(widget._buttons["gridcraft"].isHidden())
                widget.check_button.click()
                widget._future.result(timeout=5)
                widget._poll()
                self.assertEqual(widget._labels["pdfcraft"].text(), "Не установлен")
                self.assertIn("PdfCraft: GitHub недоступен", widget.feedback.text())
                self.assertFalse(widget.feedback.isHidden())
                self.assertTrue(widget._buttons["pdfcraft"].isHidden())
                self.assertEqual(widget._labels["gridcraft"].text(), "0.19.1 · доступна 0.20.0")
                install = widget._buttons["wordcraft"]
                self.assertEqual(install.text(), "Установить")
                self.assertTrue(install.isVisible())
                update = widget._buttons["gridcraft"]
                self.assertEqual(update.text(), "Обновить")
                self.assertTrue(update.isEnabled())
                self.assertTrue(update.isVisible())
                update.click()
                widget._future.result(timeout=5)
                widget._poll()
                self.assertFalse(update.isEnabled())
                self.assertTrue(update.isHidden())
                self.assertEqual(widget._labels["gridcraft"].text(), "0.20.0 · актуальна")
                self.assertIn("PdfCraft: GitHub недоступен", widget.feedback.text())
                self.assertEqual(bridge.install_release.call_args.args, ("gridcraft", release))

                check_release.side_effect = ReleaseRateLimitError
                widget.check_button.click()
                widget._future.result(timeout=5)
                widget._poll()
                self.assertEqual(widget.feedback.text(), str(ReleaseRateLimitError()))
                self.assertEqual(widget._labels["gridcraft"].text(), "0.20.0")
                self.assertTrue(install.isEnabled())
                self.assertTrue(install.isVisible())
            finally:
                widget.stop()
                widget.close()
                widget.deleteLater()

    def test_saved_engine_auto_update_setting_controls_startup(self):
        with tempfile.TemporaryDirectory() as directory:
            settings_file = Path(directory) / "settings.json"
            for enabled in (False, True):
                settings_file.write_text(json.dumps({"auto_update_engines": enabled}), encoding="utf-8")
                with (
                    self.subTest(enabled=enabled),
                    patch("app.ui.settings.bindings.get_settings_file_path", return_value=str(settings_file)),
                    patch.object(MultiforaMainWindow, "create_ipc_server"),
                    patch.object(CraftSettings, "update_at_startup") as update,
                ):
                    window = MultiforaMainWindow()
                    try:
                        self.assertEqual(window.auto_update_engines_checkbox.isChecked(), enabled)
                        self.assertEqual(update.call_count, int(enabled))
                    finally:
                        window.close()
                        window.deleteLater()

    def test_craft_startup_updates_only_installed_engines_with_newer_releases(self):
        versions = {"pdfcraft": "0.19.1", "wordcraft": "0.19.1", "gridcraft": "0.21.0", "photocraft": None}
        edition = {"pdfcraft": "0.20.0", "wordcraft": "0.20.0", "gridcraft": "0.20.0"}
        bridge = Mock()
        bridge.inspect_installation.side_effect = lambda key: (
            Path(f"{key}-cli.exe") if key in versions else None,
            versions.get(key),
        )
        bridge.install_release.side_effect = lambda key, *_args, **_kwargs: versions.update({key: edition[key]})

        def fetch(engine):
            if engine == "pdfcraft":
                raise CraftError("GitHub недоступен")
            version = edition[engine]
            return EngineRelease(
                f"https://github.com/storytold/{engine}/releases/download/v{version}/"
                f"{engine}-{version}-windows-x64-portable.zip",
                100,
                "a" * 64,
            )

        with (
            patch("app.ui.settings.engines.bridge", bridge),
            patch("app.ui.settings.engines.fetch_latest_release", side_effect=fetch) as check_release,
        ):
            widget = CraftSettings()
            try:
                widget.update_at_startup()
                widget._future.result(timeout=5)
                widget._poll()
                self.assertEqual(
                    [call.args[0] for call in check_release.call_args_list],
                    ["pdfcraft", "wordcraft", "gridcraft"],
                )
                bridge.install_release.assert_called_once()
                self.assertEqual(bridge.install_release.call_args.args[0], "wordcraft")
                self.assertEqual(widget._labels["wordcraft"].text(), "0.20.0 · актуальна")
                self.assertIn("PdfCraft: GitHub недоступен", widget.feedback.text())
            finally:
                widget.stop()
                widget.deleteLater()

    def test_craft_settings_update_all_continues_after_engine_error(self):
        engines = ("pdfcraft", "deckcraft", "wordcraft", "gridcraft")
        releases = {
            engine: EngineRelease(
                f"https://github.com/storytold/{engine}/releases/download/v0.20.0/"
                f"{engine}-0.20.0-windows-x64-portable.zip",
                100,
                "a" * 64,
            )
            for engine in engines
        }
        versions = {"pdfcraft": "0.19.0", "deckcraft": "0.19.0", "gridcraft": "0.20.0"}
        bridge = Mock(root=Path("engines"))
        bridge.inspect_installation.side_effect = lambda key: (
            (Path(f"{key}-cli.exe"), versions[key]) if key in versions else (None, None)
        )

        def install(key, *_args, **_kwargs):
            if key == "pdfcraft" and bridge.install_release.call_count == 1:
                raise CraftError("Загрузка не удалась")
            versions[key] = "0.20.0"

        bridge.install_release.side_effect = install
        with (
            patch("app.ui.settings.engines.bridge", bridge),
            patch("app.ui.settings.engines.fetch_latest_release", side_effect=releases.get),
        ):
            widget = CraftSettings()
            try:
                self.assertTrue(widget.update_all_button.isHidden())
                widget.check_button.click()
                widget._future.result(timeout=5)
                widget._poll()
                self.assertFalse(widget.update_all_button.isHidden())
                widget.update_all_button.click()
                self.assertFalse(widget.update_all_button.isEnabled())
                self.assertFalse(widget.check_button.isEnabled())
                widget._future.result(timeout=5)
                widget._poll()
                self.assertEqual(widget._labels["pdfcraft"].text(), "0.19.0 · доступна 0.20.0")
                self.assertEqual(widget.feedback.text(), "PdfCraft: Загрузка не удалась")
                self.assertFalse(widget.feedback.isHidden())
                self.assertEqual(widget._labels["deckcraft"].text(), "0.20.0 · актуальна")
                self.assertTrue(widget.update_all_button.isEnabled())
                widget.update_all_button.click()
                widget._future.result(timeout=5)
                widget._poll()
                self.assertEqual(widget._labels["pdfcraft"].text(), "0.20.0 · актуальна")
                self.assertTrue(widget.feedback.isHidden())
                self.assertTrue(widget.update_all_button.isHidden())
                self.assertEqual(
                    [call.args for call in bridge.install_release.call_args_list],
                    [(engine, releases[engine]) for engine in ("pdfcraft", "deckcraft", "pdfcraft")],
                )
            finally:
                widget.stop()
                widget.deleteLater()

    def test_main_window_builds_core_ui(self):
        with tempfile.TemporaryDirectory() as tmp_dir:
            settings_path = os.path.join(tmp_dir, "settings.json")
            with (
                patch(
                    "app.ui.settings.bindings.get_settings_file_path",
                    return_value=settings_path,
                ),
                patch.object(MultiforaMainWindow, "create_ipc_server", return_value=None),
                patch.object(MultiforaMainWindow, "context_menu_installed", return_value=False),
                patch.object(MultiforaMainWindow, "_save_settings_if_ready"),
            ):
                window = MultiforaMainWindow()

            try:
                app_margins = window.centralWidget().layout().contentsMargins()
                self.assertEqual(app_margins.left(), app_margins.right())
                self.assertEqual(app_margins.left(), 0)
                self.assertEqual(window.windowTitle(), "Мультифора")
                self.assertEqual(window.combo_templates.currentText(), "Добавить текст")
                self.assertEqual(window.template_add_position.currentText(), "В начало")
                self.assertFalse(window.template_add_text.isHidden())
                self.assertIsNotNone(window.operations_stack)
                self.assertEqual(window.operations_stack.count(), 6)
                self.assertEqual(window.operations_tab_bar.count(), 6)
                bar = window.operations_tab_bar
                for index in range(bar.count()):
                    button = bar.group.button(index)
                    self.assertFalse(button.icon().isNull())
                    self.assertEqual(button.toolButtonStyle(), Qt.ToolButtonStyle.ToolButtonTextBesideIcon)
                    self.assertEqual(button.height(), TAB_BAR_HEIGHT)
                self.assertEqual(window.operations_stack.currentWidget().objectName(), "rename_page")
                self.assertIsInstance(window._ext_filter_menu, ScrollableFilterMenu)
                self.assertIsInstance(window._type_filter_menu, ScrollableFilterMenu)
                for button, menu, name, label in (
                    (window.btn_ext_filter, window._ext_filter_menu, "Расширения", "Расширения"),
                    (window.btn_type_filter, window._type_filter_menu, "Типы файлов", "Все типы"),
                ):
                    self.assertEqual(button.text(), label)
                    self.assertEqual(menu.accessibleName(), name)
                    self.assertEqual(menu.actions()[0].text(), "Снять все отметки")
                self.assertNotIn("__noext__", window._ext_filter_actions)
                self.assertIn("__otherext__", window._ext_filter_actions)
                for extension in (".7z", ".afdesign", ".avif"):
                    self.assertNotIn(extension, window._ext_filter_actions)
                for extension in (".docx", ".pdf", ".png", ".tif", ".tiff"):
                    self.assertIn(extension, window._ext_filter_actions)
                self.assertEqual(
                    window._ext_filter_menu.filter_list.count(),
                    len(window._ext_filter_actions),
                )
                self.assertLessEqual(
                    window._ext_filter_menu.filter_list.height(),
                    FIELD_HEIGHT * 8 + 2,
                )
                header_positions = [
                    window._list_header_layout.getItemPosition(window._list_header_layout.indexOf(widget))
                    for widget in (
                        window.input_search,
                        window.btn_ext_filter,
                        window.btn_type_filter,
                        window.btn_queue_clear,
                    )
                ]
                self.assertEqual(window._list_header_layout.count(), 4)
                self.assertEqual([position[:2] for position in header_positions], [(0, column) for column in range(4)])
                self.assertEqual(window.btn_queue_clear.text(), "Очистить")
                self.assertTrue(window.btn_queue_clear.icon().isNull())
                self.assertEqual(window.btn_queue_clear.height(), FIELD_HEIGHT)
                self.assertFalse(window.btn_queue_clear.isEnabled())
                self.assertTrue(window.file_scroll_buttons.top_button.isHidden())
                self.assertTrue(window.file_scroll_buttons.bottom_button.isHidden())
                self.assertEqual(
                    window._clear_ext_filter_action.text(),
                    "Снять все отметки",
                )
                self.assertEqual(
                    window._clear_type_filter_action.text(),
                    "Снять все отметки",
                )
                self.assertEqual(
                    window._select_all_ext_filter_action.text(),
                    "Вернуть все отметки",
                )
                self.assertEqual(
                    window._select_all_type_filter_action.text(),
                    "Вернуть все отметки",
                )

                filter_path = os.path.join(tmp_dir, "filter.txt")
                with open(filter_path, "wb") as stream:
                    stream.write(b"test")
                window.files = [FileItem(filter_path)]
                window.update_file_list()
                self.assertTrue(window.btn_queue_clear.isEnabled())

                window._clear_type_filter_action.trigger()
                self.assertTrue(all(not action.isChecked() for action in window._type_filter_actions.values()))
                self.assertEqual(window.list_files.model().files(), [])
                self.assertEqual(window.btn_type_filter.text(), "Типы: 0")
                self.assertTrue(
                    all(
                        window._type_filter_menu.filter_list.item(index).checkState() == Qt.CheckState.Unchecked
                        for index in range(window._type_filter_menu.filter_list.count())
                    )
                )
                window._select_all_type_filter_action.trigger()
                self.assertTrue(all(action.isChecked() for action in window._type_filter_actions.values()))
                self.assertTrue(
                    all(
                        window._type_filter_menu.filter_list.item(index).checkState() == Qt.CheckState.Checked
                        for index in range(window._type_filter_menu.filter_list.count())
                    )
                )

                for action in window._type_filter_actions.values():
                    action.setChecked(True)
                window._clear_ext_filter_action.trigger()
                self.assertTrue(all(not action.isChecked() for action in window._ext_filter_actions.values()))
                self.assertEqual(window.list_files.model().files(), [])
                self.assertEqual(window.btn_ext_filter.text(), "Расширения: 0")
                self.assertTrue(
                    all(
                        window._ext_filter_menu.filter_list.item(index).checkState() == Qt.CheckState.Unchecked
                        for index in range(window._ext_filter_menu.filter_list.count())
                    )
                )
                window._select_all_ext_filter_action.trigger()
                self.assertTrue(all(action.isChecked() for action in window._ext_filter_actions.values()))

                rename_only_path = os.path.join(tmp_dir, "filter.afdesign")
                with open(rename_only_path, "wb") as stream:
                    stream.write(b"test")
                rename_only_item = FileItem(rename_only_path)
                window.files.append(rename_only_item)
                window._clear_ext_filter_action.trigger()
                window._ext_filter_actions["__otherext__"].setChecked(True)
                self.assertEqual(window.list_files.model().files(), [rename_only_item])
                window.input_search.setText("несуществующий файл")
                self.assertEqual(window.list_files.model().files(), [])
                self.assertTrue(window.btn_queue_clear.isEnabled())
                with patch(
                    "app.ui.queue.file_commands.show_app_confirmation_with_checkbox",
                    side_effect=[(False, False), (True, False)],
                ) as confirm:
                    window.btn_queue_clear.click()
                    self.assertEqual(len(window.files), 2)
                    window.btn_queue_clear.click()
                self.assertEqual(confirm.call_count, 2)
                self.assertEqual(window.files, [])
                self.assertTrue(os.path.isfile(filter_path))
                self.assertTrue(os.path.isfile(rename_only_path))
                self.assertFalse(window.btn_queue_clear.isEnabled())
                self.assertFalse(window.btn_compress.isEnabled())
                self.assertFalse(window.progress_dialog.isModal())
                self.assertEqual(
                    window.progress_dialog.windowModality(),
                    Qt.WindowModality.NonModal,
                )
                self.assertEqual(
                    window.progress_dialog.cancel_button.sizePolicy().horizontalPolicy(),
                    QSizePolicy.Policy.Expanding,
                )
                self.assertEqual(
                    window.progress_dialog.cancel_button.property("buttonVariant"),
                    "secondary",
                )
                self.assertEqual(
                    window.progress_dialog.cancel_button.styleSheet(),
                    build_standard_button_style(
                        window._effective_theme_mode,
                        "secondary",
                    ),
                )
                tab_labels = [
                    window.operations_tab_bar.tabText(index) for index in range(window.operations_tab_bar.count())
                ]
                self.assertEqual(
                    tab_labels,
                    [
                        "Переименование",
                        "Конвертация",
                        "Сжатие",
                        "Объединение",
                        "Настройки",
                        "Справка",
                    ],
                )

                with patch.object(window, "context_menu_installed", return_value=False):
                    settings_widget = window._ensure_settings_panel_widget()
                self.assertIsNotNone(settings_widget)
                about_page = window._ensure_help_panel_widget()
                about_texts = [label.text() for label in about_page.findChildren(QLabel)]
                self.assertIn(f"Версия: {APP_VERSION}", about_texts)
                credits = next(
                    label for label in about_page.findChildren(QLabel) if "командой ArtCraft" in label.text()
                )
                with patch("app.ui.settings.panel.QDesktopServices.openUrl") as open_notice:
                    credits.linkActivated.emit("licenses")
                self.assertTrue(Path(open_notice.call_args.args[0].toLocalFile()).is_file())
                self.assertEqual(
                    window.about_icon_label.alignment(),
                    Qt.AlignmentFlag.AlignCenter,
                )
                self.assertEqual(
                    window.about_title_label.alignment(),
                    Qt.AlignmentFlag.AlignCenter,
                )
                self.assertEqual(
                    window.about_version_label.alignment(),
                    Qt.AlignmentFlag.AlignCenter,
                )
                self.assertTrue(window.about_version_label.property("aboutVersionBadge"))
                self.assertEqual(about_page.findChildren(QScrollArea), [])
                self.assertNotIn(
                    "Лицензия MIT  •  Свободное программное обеспечение",
                    about_texts,
                )
                standard_buttons = [
                    button for button in window.findChildren(QPushButton) if button.property("buttonVariant")
                ]
                self.assertTrue(standard_buttons)
                large_buttons = {
                    window.btn_apply_rename,
                    window.btn_merge,
                    window.btn_compress,
                    window.btn_convert,
                }
                for button in standard_buttons:
                    expected_height = ACTION_BUTTON_HEIGHT
                    if button in large_buttons or button in window.operation_result_panel.action_buttons:
                        expected_height = MAIN_BUTTON_HEIGHT
                    if button.property("fileScrollButton"):
                        expected_height = FILE_SCROLL_BUTTON_SIZE
                    self.assertEqual(button.height(), expected_height, button.text())
                navigation = window.settings_nav.findChildren(QPushButton, "settings_nav_item")
                self.assertEqual(
                    [button.text() for button in navigation], ["Основные", "Очередь файлов", "Windows", "Движки"]
                )
                pages = [window.settings_pages.widget(index) for index in range(window.settings_pages.count())]
                self.assertEqual(
                    [page.accessibleName() for page in pages],
                    ["Основные настройки", "Очередь файлов", "Интеграция Windows", "Движки ArtCraft"],
                )
                craft_page_layout = pages[3].widget().layout()
                craft_card = window.craft_settings.parentWidget()
                feedback = window.craft_settings.feedback
                self.assertIs(feedback.parentWidget(), craft_card.parentWidget())
                self.assertEqual(craft_page_layout.indexOf(feedback), craft_page_layout.indexOf(craft_card) + 1)
                self.assertTrue(feedback.isHidden())
                for button, text, title in (
                    (window.desktop_shortcut_button, "Создать ярлык", "Ярлык на рабочем столе"),
                    (window.start_menu_shortcut_button, "Создать ярлык", "Ярлык в меню «Пуск»"),
                    (
                        window.context_menu_button,
                        "Добавить пункт",
                        "«Добавить в Мультифору»",
                    ),
                ):
                    self.assertEqual(button.text(), text)
                    self.assertIn(title, button.accessibleDescription())
                    self.assertIn(
                        title,
                        [label.text() for label in button.parentWidget().findChildren(QLabel)],
                    )
                    self.assertEqual(button.property("buttonVariant"), "secondary")
                    self.assertEqual(button.cursor().shape(), Qt.CursorShape.PointingHandCursor)
                for installed, text, variant in (
                    (True, "Удалить пункт", "danger"),
                    (False, "Добавить пункт", "secondary"),
                ):
                    with patch.object(window, "context_menu_installed", return_value=installed):
                        window.update_context_menu_button()
                    self.assertEqual(window.context_menu_button.text(), text)
                    self.assertEqual(window.context_menu_button.property("buttonVariant"), variant)
                guide = window.support_page.commands["guide"]
                self.assertEqual(guide.accessibleName(), "Руководство")
                with patch(
                    "app.ui.operations.tabs.QDesktopServices.openUrl",
                    return_value=True,
                ) as open_url:
                    QTest.keyClick(guide, Qt.Key.Key_Space)
                open_url.assert_called_once()
                self.assertEqual(
                    open_url.call_args.args[0].toString(),
                    GUIDE_URL,
                )
                feedback = window.support_page.commands["feedback"]
                self.assertEqual(feedback.accessibleName(), "Обратная связь")
                with patch("app.ui.operations.tabs.QDesktopServices.openUrl", return_value=True) as open_url:
                    QTest.keyClick(feedback, Qt.Key.Key_Space)
                open_url.assert_called_once()
                self.assertEqual(
                    open_url.call_args.args[0].toString(),
                    "https://forms.yandex.ru/u/6b14fb6828697b3a35ce6c2a/",
                )
                behavior_labels = [label.text() for label in pages[0].findChildren(QLabel)]
                self.assertIn("Проверять обновления при запуске", behavior_labels)
                self.assertNotIn(
                    "Проверять обновления при запуске",
                    about_texts,
                )
                self.assertIn(
                    "После каких операций очищать очередь",
                    [label.text() for label in pages[1].findChildren(QLabel)],
                )
                self.assertFalse(window.auto_clear_enabled_checkbox.isChecked())
                self.assertFalse(window.auto_clear_rename_checkbox.isEnabled())
                self.assertFalse(window.auto_clear_convert_checkbox.isChecked())
                self.assertFalse(window.auto_clear_convert_checkbox.isEnabled())
                self.assertIs(
                    window.operation_result_panel.launch_stack.currentWidget(),
                    window.btn_apply_rename,
                )
                self.assertEqual(window.btn_apply_rename.text(), "Переименовать (Enter)")
                self.assertEqual(window.btn_apply_rename.property("buttonVariant"), "primary")
                pdf_output = window.pdf_output_path_section
                self.assertEqual(pdf_output.mode, "alongside")
                pdf_output.mode_selector.menu().actions()[0].trigger()
                self.assertEqual(pdf_output.mode, "replace")
                original_index = window.operations_tab_bar.currentIndex()
                window.operations_tab_bar.setCurrentIndex(window._settings_tab_index)
                self.assertFalse(window.settings_panel_host.isHidden())
                self.assertFalse(window.settings_panel_widget.isHidden())
                self.assertTrue(window.help_panel_widget.isHidden())
                self.assertEqual(_collect_settings_data(window)["operations_tab_index"], original_index)
                window.show()
                window.resize(900, 550)
                QApplication.processEvents()
                self.assertTrue(navigation[0].isChecked())
                navigation[0].setFocus()
                QTest.keyClick(navigation[0], Qt.Key.Key_Down)
                self.assertTrue(navigation[1].isChecked())
                self.assertIs(window.settings_pages.currentWidget(), pages[1])
                rename, convert, compress = (
                    window.auto_clear_rename_checkbox,
                    window.auto_clear_convert_checkbox,
                    window.auto_clear_compress_checkbox,
                )
                self.assertEqual(rename.x(), convert.x())
                self.assertEqual(convert.x(), compress.x())
                self.assertLess(rename.y(), convert.y())
                self.assertLess(convert.y(), compress.y())
                QTest.keyClick(window.auto_clear_enabled_checkbox, Qt.Key.Key_Space)
                self.assertTrue(window.auto_clear_rename_checkbox.isEnabled())
                window.auto_clear_rename_checkbox.setChecked(True)
                settings_data = _collect_settings_data(window)
                self.assertTrue(settings_data["auto_clear_enabled"])
                self.assertTrue(settings_data["auto_clear_by_operation"]["rename"])
                navigation[2].click()
                self.assertIs(window.settings_pages.currentWidget(), pages[2])
                self.assertTrue(window.auto_clear_merge_checkbox.isHidden())
                for theme in ("light", "dark"):
                    window.theme_mode_combo.setCurrentIndex(window.theme_mode_combo.findData(theme))
                    QApplication.processEvents()
                    self.assertEqual(window._effective_theme_mode, theme)
                    self.assertTrue(navigation[2].isChecked())
                    self.assertEqual(pages[2].horizontalScrollBar().maximum(), 0)
                    for button in (
                        window.desktop_shortcut_button,
                        window.start_menu_shortcut_button,
                        window.context_menu_button,
                    ):
                        option = QStyleOptionButton()
                        button.initStyleOption(option)
                        content = button.style().subElementRect(
                            QStyle.SubElement.SE_PushButtonContents,
                            option,
                            button,
                        )
                        self.assertGreaterEqual(content.width(), option.fontMetrics.horizontalAdvance(button.text()))
                with patch.object(window, "create_windows_shortcut", return_value=True):
                    window.desktop_shortcut_button.click()
                self.assertTrue(window.settings_feedback.isVisible())
                self.assertEqual(window.settings_feedback.text(), "Ярлык на рабочем столе создан.")
                window.status_bar.showMessage("Проверяем обновления")
                QApplication.processEvents()
                settings_height_with_message = pages[2].height()
                self.assertTrue(window.status_bar.isHidden())
                window.status_bar.clearMessage()
                QApplication.processEvents()
                self.assertTrue(window.status_bar.isHidden())
                self.assertEqual(pages[2].height(), settings_height_with_message)
                self.assertEqual(
                    window.operations_tab_bar.currentIndex(),
                    window._settings_tab_index,
                )
                self.assertTrue(
                    all(
                        window.operations_tab_bar.group.button(index).isVisible()
                        for index in range(window.operations_tab_bar.count())
                    )
                )
                captured_help_dialog = {}

                def inspect_help_dialog(dialog):
                    captured_help_dialog["dialog"] = dialog
                    self.assertTrue(dialog.isModal())
                    self.assertEqual(dialog.windowTitle(), "О программе")
                    self.assertIs(window.help_panel_widget.parentWidget(), dialog)
                    self.assertFalse(window.help_panel_widget.isHidden())
                    buttons = dialog.findChildren(QPushButton)
                    self.assertIn(window.about_github_button, buttons)
                    self.assertIn(window.about_guide_button, buttons)
                    with patch("app.ui.settings.panel.QDesktopServices.openUrl") as open_url:
                        window.about_github_button.click()
                        self.assertEqual(
                            open_url.call_args.args[0].toString(),
                            "https://github.com/VseMirka200/multifora",
                        )
                        window.about_guide_button.click()
                        self.assertEqual(
                            open_url.call_args.args[0].toString(),
                            DOCUMENTATION_URL,
                        )
                    self.assertEqual(dialog.minimumSize(), dialog.maximumSize())
                    self.assertFalse(dialog.isSizeGripEnabled())
                    return int(QDialog.DialogCode.Rejected)

                with patch.object(QDialog, "exec", new=inspect_help_dialog):
                    window.support_page.commands["help"].click()
                self.assertIn("dialog", captured_help_dialog)
                with patch.object(
                    QDialog,
                    "exec",
                    new=lambda dialog: int(QDialog.DialogCode.Rejected),
                ):
                    window.support_page.commands["help"].click()
                self.assertFalse(window.settings_panel_widget.isHidden())
                self.assertTrue(window.help_panel_widget.isHidden())
                self.assertIs(about_page.parentWidget(), window.settings_panel_host)
                window.hide_settings_panel()
                self.assertTrue(window.settings_panel_host.isHidden())

                window.operations_tab_bar.setCurrentIndex(window._help_tab_index)
                guide = window.support_page.commands["guide"]
                save = window.support_page.commands["save"]
                guide_card = guide.parentWidget()
                other_card = save.parentWidget()
                self.assertIsNot(guide_card, other_card)
                self.assertEqual(set(window.support_page.commands), {"guide", "updates", "save", "feedback", "help"})
                self.assertEqual(len({button.parentWidget() for button in window.support_page.commands.values()}), 5)
                self.assertFalse(window.support_page.icons["guide"].pixmap().isNull())
                check_updates = window.support_page.commands["updates"]
                self.assertEqual(check_updates.accessibleName(), "Проверить обновления")
                for theme in ("light", "dark"):
                    window.apply_theme_mode(theme)
                    QApplication.processEvents()
                    self.assertEqual(window.operations_tab_bar.styleSheet(), build_operations_tab_bar_style(theme))
                    self.assertEqual(
                        window.btn_apply_rename.styleSheet(), build_standard_button_style(theme, "primary")
                    )
                    self.assertTrue(guide.isVisible())
                    self.assertTrue(feedback.isVisible())
                    self.assertFalse(window.support_page.icons["feedback"].pixmap().isNull())
                    self.assertFalse(window.support_page.icons["updates"].pixmap().isNull())
                    self.assertGreater(other_card.y(), guide_card.y() + guide_card.height())
                    self.assertEqual(guide.objectName(), save.objectName())
                    self.assertEqual(guide.minimumHeight(), save.minimumHeight())
                window.hide_settings_panel()

                running_worker = Mock()
                running_worker.isRunning.return_value = True
                window.file_worker = running_worker
                with patch("app.ui.window.main.QMessageBox.warning") as warning:
                    for callback in (
                        window.apply_rename,
                        window.convert_files_dual_combo,
                        window.compress_files,
                        window.merge_files,
                    ):
                        callback()
                    self.assertEqual(warning.call_count, 4)
                self.assertIs(window.file_worker, running_worker)
            finally:
                if hasattr(window, "queue_timer"):
                    window.queue_timer.stop()
                if hasattr(window, "_settings_save_timer"):
                    window._settings_save_timer.stop()
                window.deleteLater()

    def test_context_menu_registration_at_startup_respects_saved_setting(self):
        for enabled in (False, True):
            with (
                self.subTest(enabled=enabled),
                patch.object(MultiforaMainWindow, "create_ipc_server"),
                patch.object(MultiforaMainWindow, "init_logging"),
                patch.object(MultiforaMainWindow, "process_startup_queue"),
                patch("app.ui.settings.bindings.get_settings_file_path", return_value="settings.json"),
                patch(
                    "app.ui.settings.bindings.read_settings",
                    return_value={"windows_context_menu": enabled},
                ),
                patch("app.infrastructure.windows.context_menu.available", return_value=True),
                patch("app.infrastructure.windows.context_menu.is_registered", return_value=False) as is_registered,
                patch("app.infrastructure.windows.context_menu.register", return_value="multifora.exe") as register,
                patch("app.infrastructure.windows.context_menu.refresh_shell") as refresh,
            ):
                window = MultiforaMainWindow()
                try:
                    self.assertEqual(window.windows_context_menu_enabled, enabled)
                    if enabled:
                        is_registered.assert_any_call(verify_multiselect=True)
                        register.assert_called_once_with()
                        refresh.assert_called_once_with()
                    else:
                        self.assertFalse(
                            any(call.kwargs.get("verify_multiselect") for call in is_registered.call_args_list)
                        )
                        register.assert_not_called()
                        refresh.assert_not_called()
                finally:
                    window.queue_timer.stop()
                    window._settings_save_timer.stop()
                    window.deleteLater()

    def test_settings_navigation_animates_selection_for_mouse_and_keyboard(self):
        with (
            patch.object(MultiforaMainWindow, "create_ipc_server"),
            patch.object(MultiforaMainWindow, "init_logging"),
            patch.object(MultiforaMainWindow, "load_settings"),
            patch.object(MultiforaMainWindow, "save_settings"),
            patch.object(MultiforaMainWindow, "process_startup_queue"),
        ):
            window = MultiforaMainWindow()
            try:
                window.show()
                window.operations_tab_bar.setCurrentIndex(window._settings_tab_index)
                QApplication.processEvents()
                nav = window.settings_nav
                indicator = nav.findChild(QFrame, "navigation_indicator")
                animation = nav._indicator_animation
                first, second, third = (nav.group.button(index) for index in range(3))
                self.assertEqual(indicator.geometry(), first.geometry())
                self.assertIs(nav.childAt(first.geometry().center()), first)

                def edge_colors(button) -> set[str]:
                    image = nav.grab().toImage()
                    scale = image.devicePixelRatio()
                    x = round((button.geometry().right() - 16) * scale)
                    y = round(button.geometry().top() * scale)
                    return {image.pixelColor(x, row).name() for row in range(y - 1, y + 3)}

                QTest.mousePress(second, Qt.MouseButton.LeftButton)
                self.assertTrue(second.hasFocus())
                self.assertEqual(window.settings_pages.currentIndex(), 0)
                self.assertEqual(indicator.geometry(), first.geometry())
                self.assertEqual(edge_colors(second), {standard_palette(window._effective_theme_mode)["bg"]})

                QTest.mouseRelease(second, Qt.MouseButton.LeftButton)
                self.assertEqual(window.settings_pages.currentIndex(), 1)
                self.assertEqual(animation.state(), QAbstractAnimation.State.Running)
                animation.setCurrentTime(animation.duration() // 3)
                partial = indicator.geometry()
                self.assertLess(first.y(), partial.y())
                self.assertLess(partial.y(), second.y())

                second.setFocus()
                QTest.keyClick(second, Qt.Key.Key_Down)
                self.assertEqual(window.settings_pages.currentIndex(), 2)
                self.assertEqual(indicator.geometry(), partial)
                self.assertTrue(third.hasFocus())
                palette = standard_palette(window._effective_theme_mode)
                # На дробном масштабе Qt сглаживает тонкую рамку между строками пикселей.
                self.assertTrue(edge_colors(indicator) - {palette["bg"], palette["inactive_accent"]})
                self.assertEqual(edge_colors(third), {palette["bg"]})
                animation.setCurrentTime(animation.duration())
                self.assertEqual(indicator.geometry(), third.geometry())

                for theme in ("light", "dark"):
                    with self.subTest(theme=theme):
                        window.apply_theme_mode(theme)
                        QApplication.processEvents()
                        point = third.mapTo(nav, QPoint(third.width() - 8, third.height() // 2))
                        image = nav.grab().toImage()
                        scale = image.devicePixelRatio()
                        color = image.pixelColor(round(point.x() * scale), round(point.y() * scale))
                        self.assertEqual(color.name(), standard_palette(theme)["inactive_accent"])

                window.settings_pages.setCurrentIndex(0)
                animation.setCurrentTime(animation.duration())
                self.assertTrue(first.isChecked())
                self.assertEqual(indicator.geometry(), first.geometry())
            finally:
                window.queue_timer.stop()
                window._settings_save_timer.stop()
                window.deleteLater()

    def test_settings_feedback_reports_save_and_shortcut_results(self):
        with (
            patch.object(MultiforaMainWindow, "context_menu_installed", return_value=False),
            patch.object(MultiforaMainWindow, "create_ipc_server"),
            patch.object(MultiforaMainWindow, "init_logging"),
            patch.object(MultiforaMainWindow, "load_settings"),
            patch.object(MultiforaMainWindow, "process_startup_queue"),
            patch("app.ui.settings.bindings.get_settings_file_path", return_value="settings.json"),
            patch("app.ui.settings.bindings.write_settings") as write_settings,
            patch("app.ui.settings.bindings._log_settings_error"),
        ):
            window = MultiforaMainWindow()
            try:
                window.show()
                window.initial_load_complete = True
                window._settings_save_timer.setInterval(0)
                window.operations_tab_bar.setCurrentIndex(window._settings_tab_index)
                QApplication.processEvents()
                feedback = window.settings_feedback
                self.assertTrue(feedback.isHidden())
                self.assertIs(feedback.parentWidget(), window.settings_pages.currentWidget().widget())

                QTest.keyClick(window.disable_warning_dialogs_checkbox, Qt.Key.Key_Space)
                QApplication.processEvents()
                self.assertTrue(write_settings.call_args.args[1]["disable_warning_dialogs"])
                self.assertTrue(feedback.isVisible())
                self.assertEqual(feedback.text(), "Настройки применены.")

                window.settings_pages.setCurrentIndex(1)
                self.assertTrue(feedback.isHidden())
                write_settings.side_effect = OSError("ошибка записи")
                QTest.keyClick(window.auto_clear_enabled_checkbox, Qt.Key.Key_Space)
                QApplication.processEvents()
                self.assertEqual(feedback.text(), "Не удалось сохранить настройки.")

                write_settings.side_effect = None
                QTest.keyClick(window.auto_clear_enabled_checkbox, Qt.Key.Key_Space)
                window.settings_pages.setCurrentIndex(2)
                windows_page = window.settings_pages.currentWidget().widget()
                self.assertIs(feedback.parentWidget(), windows_page)
                windows_layout = windows_page.layout()
                self.assertEqual(windows_layout.indexOf(feedback), 2)
                explorer_card = windows_layout.itemAt(1).widget()
                with patch.object(window, "create_windows_shortcut", side_effect=(True, False)):
                    window.start_menu_shortcut_button.click()
                    QApplication.processEvents()
                    self.assertTrue(feedback.isVisible())
                    self.assertGreater(feedback.y(), explorer_card.geometry().bottom())
                    self.assertEqual(feedback.text(), "Ярлык в меню «Пуск» создан.")
                    window.desktop_shortcut_button.click()
                    self.assertEqual(feedback.text(), "Не удалось создать ярлык на рабочем столе.")
                window.settings_pages.setCurrentIndex(0)
                self.assertIs(feedback.parentWidget(), window.settings_pages.currentWidget().widget())
                self.assertFalse(feedback.isVisible())
            finally:
                window.deleteLater()

    def test_rename_confirmation_uses_enter_and_escape(self):
        with (
            tempfile.TemporaryDirectory() as directory,
            patch.object(MultiforaMainWindow, "create_ipc_server"),
            patch.object(MultiforaMainWindow, "init_logging"),
            patch.object(MultiforaMainWindow, "load_settings"),
            patch.object(MultiforaMainWindow, "save_settings"),
            patch.object(MultiforaMainWindow, "process_startup_queue"),
            patch.object(MultiforaMainWindow, "_show_operation_starting"),
            patch.object(MultiforaMainWindow, "_show_progress_dialog"),
        ):
            source = Path(directory) / "source.txt"
            target = source.with_name("test_source.txt")
            source.write_text("Проверка переименования", encoding="utf-8")
            window = MultiforaMainWindow()
            try:
                window.show()
                window.add_files([str(source)])
                window.template_add_text.setText("test_")
                self.assertTrue(window.btn_apply_rename.isEnabled())
                labels = []

                def press_key(key):
                    dialog = QApplication.activeModalWidget()
                    if dialog is None:
                        return
                    yes = dialog.findChild(QPushButton, "appMessageButton_yes")
                    no = dialog.findChild(QPushButton, "appMessageButton_no")
                    labels.append((yes.text(), no.text()))
                    QTest.keyClick(no, key)
                    if dialog.isVisible():
                        dialog.reject()

                QTimer.singleShot(30, lambda: press_key(Qt.Key.Key_Escape))
                window.btn_apply_rename.click()
                self.assertIsNone(window.file_worker)
                self.assertTrue(source.is_file())

                QTimer.singleShot(30, lambda: press_key(Qt.Key.Key_Return))
                window.btn_apply_rename.click()
                self.assertIsNotNone(window.file_worker)
                self.assertTrue(window.file_worker.wait(5000))
                QApplication.processEvents()
                self.assertFalse(source.exists())
                self.assertEqual(target.read_text(encoding="utf-8"), "Проверка переименования")
                self.assertEqual(labels, [("Переименовать (Enter)", "Отмена (Esc)")] * 2)
            finally:
                window.queue_timer.stop()
                window._settings_save_timer.stop()
                window.deleteLater()

    def test_enter_and_function_keys_launch_only_the_active_operation(self):
        with (
            patch.object(MultiforaMainWindow, "apply_rename") as rename,
            patch.object(MultiforaMainWindow, "convert_files_dual_combo") as convert,
            patch.object(MultiforaMainWindow, "compress_files") as compress,
            patch.object(MultiforaMainWindow, "merge_files") as merge,
            patch.object(MultiforaMainWindow, "create_ipc_server"),
            patch.object(MultiforaMainWindow, "init_logging"),
            patch.object(MultiforaMainWindow, "load_settings"),
            patch.object(MultiforaMainWindow, "process_startup_queue"),
            patch.object(MultiforaMainWindow, "context_menu_installed", return_value=False),
            patch.object(MultiforaMainWindow, "_save_settings_if_ready"),
        ):
            window = MultiforaMainWindow()
            try:
                window.show()
                window.activateWindow()
                QApplication.processEvents()
                actions = {"rename": rename, "convert": convert, "compress": compress, "merge": merge}
                keys = {"rename": Qt.Key.Key_F5, "convert": Qt.Key.Key_F6,
                        "compress": Qt.Key.Key_F7, "merge": Qt.Key.Key_F8}
                for index in range(window.operations_tab_bar.count()):
                    operation = window.operations_tab_bar.tabData(index)
                    if operation not in actions:
                        continue
                    with self.subTest(operation=operation):
                        window.operations_tab_bar.setCurrentIndex(index)
                        for button in window.launch_buttons.values():
                            button.setEnabled(True)
                        window.input_search.setFocus()
                        QApplication.processEvents()
                        window._sync_queue_operation_summary()
                        launch = window.launch_buttons[operation]
                        self.assertTrue(launch.text().endswith("(Enter)"))
                        for key in keys.values():
                            QTest.keyClick(window.input_search, key)
                        QTest.keyClick(window.input_search, Qt.Key.Key_Return)
                        QTest.keyClick(window.input_search, Qt.Key.Key_Enter)
                        queue = window.merge_pages_panel.sources if operation == "merge" else window.list_files
                        queue.setFocus()
                        QTest.keyClick(queue, Qt.Key.Key_Return)
                        launch.setEnabled(False)
                        QTest.keyClick(window.input_search, Qt.Key.Key_Return)
                        QTest.keyClick(window.input_search, keys[operation])
                        for name, action in actions.items():
                            self.assertEqual(action.call_count, 4 if name == operation else 0)
                            action.reset_mock()
            finally:
                window.deleteLater()

    def test_progress_dialog_expands_for_wrapped_status(self):
        with tempfile.TemporaryDirectory() as tmp_dir:
            settings_path = os.path.join(tmp_dir, "settings.json")
            with (
                patch(
                    "app.ui.settings.bindings.get_settings_file_path",
                    return_value=settings_path,
                ),
                patch.object(MultiforaMainWindow, "create_ipc_server", return_value=None),
            ):
                window = MultiforaMainWindow()

            try:
                window._show_progress_dialog("PDF сжат и заменен (Авто (стандарт)): ВСР 15.pdf (-38.7%)")
                self.app.processEvents()

                left, _top, right, _bottom = DIALOG_MARGINS
                available_width = window.progress_dialog.width() - left - right
                required_height = window.progress_dialog.status_label.heightForWidth(available_width)
                self.assertGreater(
                    required_height,
                    window.progress_dialog.status_label.fontMetrics().height(),
                )
                self.assertGreaterEqual(
                    window.progress_dialog.status_label.minimumHeight(),
                    required_height,
                )
                window._show_progress_dialog("Длинная строка о конвертации " * 100)
                self.app.processEvents()
                self.assertGreater(
                    window.progress_dialog.status_label.minimumHeight(),
                    window.progress_dialog.status_scroll.maximumHeight(),
                )
                self.assertLessEqual(
                    window.progress_dialog.status_scroll.maximumHeight(),
                    max(80, window.progress_dialog.screen().availableGeometry().height() // 3),
                )
            finally:
                if hasattr(window, "queue_timer"):
                    window.queue_timer.stop()
                if hasattr(window, "_settings_save_timer"):
                    window._settings_save_timer.stop()
                window.deleteLater()

    def test_file_columns_sort_in_both_directions(self):
        with tempfile.TemporaryDirectory() as tmp_dir:
            first_dir = os.path.join(tmp_dir, "01")
            second_dir = os.path.join(tmp_dir, "02")
            os.makedirs(first_dir)
            os.makedirs(second_dir)
            first_path = os.path.join(second_dir, "zeta.txt")
            second_path = os.path.join(first_dir, "alpha.pdf")
            for path in (first_path, second_path):
                with open(path, "wb") as stream:
                    stream.write(b"test")

            settings_path = os.path.join(tmp_dir, "settings.json")
            with (
                patch(
                    "app.ui.settings.bindings.get_settings_file_path",
                    return_value=settings_path,
                ),
                patch.object(MultiforaMainWindow, "create_ipc_server", return_value=None),
            ):
                window = MultiforaMainWindow()

            try:
                window.files = [FileItem(first_path), FileItem(second_path)]
                window.update_file_list()
                column = window.list_files.model().COLUMN_OLD_NAME

                window.on_file_header_clicked(column)
                self.assertEqual(
                    [item.name for item in window.files],
                    ["alpha.pdf", "zeta.txt"],
                )
                self.assertTrue(window.list_files.horizontalHeader().isSortIndicatorShown())
                self.assertEqual(window._column_sort_order, Qt.SortOrder.AscendingOrder)
                self.assertTrue(window.list_files.dragEnabled())

                window.on_file_header_clicked(column)
                self.assertEqual(
                    [item.name for item in window.files],
                    ["zeta.txt", "alpha.pdf"],
                )
                self.assertEqual(window._column_sort_order, Qt.SortOrder.DescendingOrder)
                self.assertTrue(window.list_files.dragEnabled())

                window.on_file_header_clicked(column)
                self.assertIsNone(window._column_sort_section)
                self.assertFalse(window.list_files.horizontalHeader().isSortIndicatorShown())
                self.assertTrue(window.list_files.dragEnabled())

                folder_column = window.list_files.model().COLUMN_PATH
                window.on_file_header_clicked(folder_column)
                self.assertEqual(
                    [item.name for item in window.files],
                    ["alpha.pdf", "zeta.txt"],
                )
            finally:
                if hasattr(window, "queue_timer"):
                    window.queue_timer.stop()
                if hasattr(window, "_settings_save_timer"):
                    window._settings_save_timer.stop()
                window.deleteLater()

    def test_filtered_rows_can_be_reordered_without_losing_hidden_files(self):
        with tempfile.TemporaryDirectory() as tmp_dir:
            paths = [
                os.path.join(tmp_dir, "first.txt"),
                os.path.join(tmp_dir, "hidden.pdf"),
                os.path.join(tmp_dir, "second.txt"),
            ]
            for path in paths:
                with open(path, "wb") as stream:
                    stream.write(b"test")

            settings_path = os.path.join(tmp_dir, "settings.json")
            with (
                patch(
                    "app.ui.settings.bindings.get_settings_file_path",
                    return_value=settings_path,
                ),
                patch.object(MultiforaMainWindow, "create_ipc_server", return_value=None),
            ):
                window = MultiforaMainWindow()

            try:
                window.files = [FileItem(path) for path in paths]
                window.update_file_list()
                window.input_search.setText(".txt")
                self.app.processEvents()

                self.assertTrue(window.list_files.dragEnabled())
                self.assertEqual(window.list_files.model().rowCount(), 2)
                self.assertTrue(
                    window.list_files.model().moveRows(
                        window.list_files.rootIndex(),
                        0,
                        1,
                        window.list_files.rootIndex(),
                        2,
                    )
                )
                window.on_list_order_changed()

                self.assertEqual(
                    [item.name for item in window.files],
                    ["second.txt", "hidden.pdf", "first.txt"],
                )
                self.assertEqual(len(window.files), 3)
            finally:
                if hasattr(window, "queue_timer"):
                    window.queue_timer.stop()
                if hasattr(window, "_settings_save_timer"):
                    window._settings_save_timer.stop()
                window.deleteLater()

    def test_journal_opens_from_help_with_the_current_log(self):
        journal = []

        def inspect_dialog(dialog):
            viewer = dialog.findChild(QPlainTextEdit, "diagnostic_text")
            journal.append((dialog.windowTitle(), viewer.toPlainText(), viewer.isReadOnly()))
            return QDialog.DialogCode.Rejected

        with (
            patch.object(MultiforaMainWindow, "context_menu_installed", return_value=False),
            patch.object(MultiforaMainWindow, "create_ipc_server"),
            patch.object(MultiforaMainWindow, "init_logging"),
            patch.object(MultiforaMainWindow, "load_settings"),
            patch.object(MultiforaMainWindow, "process_startup_queue"),
            patch.object(MultiforaMainWindow, "_read_operation_log", return_value="Запись журнала"),
            patch.object(QDialog, "exec", new=inspect_dialog),
        ):
            window = MultiforaMainWindow()
            try:
                window.show()
                window.operations_tab_bar.setCurrentIndex(window._help_tab_index)
                self.app.processEvents()
                card = window.support_page.commands["save"]
                self.assertTrue(card.isVisible())
                card.setFocus()
                QTest.keyClick(card, Qt.Key.Key_Space)
                self.assertEqual(len(journal), 1)
                title, text, read_only = journal[0]
                self.assertIn("Журнал операций", title)
                self.assertEqual(text, "Запись журнала")
                self.assertTrue(read_only)
            finally:
                window.deleteLater()

    def test_download_logs_saves_log_file(self):
        with tempfile.TemporaryDirectory() as tmp_dir:
            settings_path = os.path.join(tmp_dir, "settings.json")
            export_path = os.path.join(tmp_dir, "multifora_logs.txt")
            source_log_path = os.path.join(tmp_dir, "source_logs.txt")
            with (
                patch(
                    "app.ui.settings.bindings.get_settings_file_path",
                    return_value=settings_path,
                ),
                patch.object(MultiforaMainWindow, "create_ipc_server", return_value=None),
            ):
                window = MultiforaMainWindow()

            try:
                window._log_lines = [
                    "[2026-01-01 10:00:00] [INFO] Запуск",
                    "[2026-01-01 10:00:01] [ERROR] Тестовая ошибка",
                ]
                with open(source_log_path, "w", encoding="utf-8") as source_log:
                    source_log.write("\n".join(window._log_lines))
                window._log_file_path = source_log_path

                with patch(
                    "app.ui.window.operation_log.QFileDialog.getSaveFileName",
                    return_value=(export_path, "Текстовые файлы (*.txt)"),
                ):
                    window.download_logs()

                with open(export_path, encoding="utf-8") as exported:
                    content = exported.read()
                self.assertIn("Тестовая ошибка", content)
                self.assertIn("Запуск", content)
            finally:
                if hasattr(window, "queue_timer"):
                    window.queue_timer.stop()
                if hasattr(window, "_settings_save_timer"):
                    window._settings_save_timer.stop()
                window.deleteLater()

    def test_queue_arrows_scroll_to_first_and_last_row(self):
        with tempfile.TemporaryDirectory() as tmp_dir:
            with (
                patch("app.ui.settings.bindings.get_settings_file_path", return_value=os.path.join(tmp_dir, "s.json")),
                patch.object(MultiforaMainWindow, "create_ipc_server", return_value=None),
            ):
                window = MultiforaMainWindow()
            try:
                for index in range(80):
                    path = Path(tmp_dir, f"item-{index:02}.txt")
                    path.touch()
                    window.files.append(FileItem(str(path)))
                window.show()
                window.update_file_list()
                QApplication.processEvents()
                scrollbar = window.list_files.verticalScrollBar()
                self.assertGreater(scrollbar.maximum(), scrollbar.minimum())
                window.list_files.select_paths([window.files[0].path])

                buttons = window.file_scroll_buttons
                top, bottom = buttons.top_button, buttons.bottom_button
                self.assertTrue(top.isHidden())
                self.assertTrue(bottom.isVisible())
                self.assertGreater(top.height(), FIELD_HEIGHT)
                self.assertGreater(bottom.height(), FIELD_HEIGHT)
                viewport = window.list_files.viewport().geometry()
                self.assertTrue(viewport.contains(top.geometry()))
                self.assertTrue(viewport.contains(bottom.geometry()))
                self.assertLess(top.geometry().bottom(), viewport.center().y())
                self.assertGreater(bottom.geometry().top(), viewport.center().y())

                scrollbar.setValue(scrollbar.maximum() // 2)
                self.assertTrue(top.isVisible())
                self.assertTrue(bottom.isVisible())
                start = scrollbar.value()
                QTest.mouseClick(buttons.bottom_button, Qt.MouseButton.LeftButton)
                self.assertEqual(scrollbar.value(), start)
                animation = buttons._scroll_animation
                animation.setCurrentTime(animation.duration() // 4)
                first_step = scrollbar.value() - start
                self.assertGreater(first_step, 0)
                animation.setCurrentTime(animation.duration() // 2)
                second_step = scrollbar.value() - start - first_step
                self.assertGreater(second_step, first_step)
                self.assertLess(scrollbar.value(), scrollbar.maximum())
                animation.setCurrentTime(animation.duration() * 3 // 4)
                self.assertLess(scrollbar.maximum() - scrollbar.value(), second_step)
                animation.setCurrentTime(animation.duration())
                self.assertEqual(scrollbar.value(), scrollbar.maximum())
                self.assertTrue(top.isVisible())
                self.assertTrue(bottom.isHidden())
                self.assertTrue(top.hasFocus())
                QTest.keyClick(top, Qt.Key.Key_Space)
                animation.setCurrentTime(animation.duration())
                self.assertEqual(scrollbar.value(), scrollbar.minimum())
                self.assertTrue(top.isHidden())
                self.assertTrue(bottom.isVisible())
                self.assertEqual(window.list_files.checked_file_items(), [window.files[0]])

                for tab in (1, 2):
                    window.operations_tab_bar.setCurrentIndex(tab)
                    QApplication.processEvents()
                    self.assertTrue(bottom.isVisible())

                window.input_search.setText("item-00")
                QApplication.processEvents()
                self.assertTrue(top.isHidden())
                self.assertTrue(bottom.isHidden())

                window.operations_tab_bar.setCurrentIndex(3)
                sources = window.merge_pages_panel.sources
                sources.addItems([f"document-{index:02}.pdf" for index in range(80)])
                QApplication.processEvents()
                merge_buttons = window.merge_source_scroll_buttons
                self.assertTrue(merge_buttons.bottom_button.isVisible())
                self.assertTrue(sources.viewport().geometry().contains(merge_buttons.bottom_button.geometry()))
                merge_buttons.bottom_button.click()
                QTest.qWait(merge_buttons._scroll_animation.duration() + 100)
                self.assertEqual(sources.verticalScrollBar().value(), sources.verticalScrollBar().maximum())
                self.assertTrue(merge_buttons.top_button.isVisible())
                self.assertTrue(merge_buttons.bottom_button.isHidden())
                sources.clear()
                QApplication.processEvents()
                self.assertTrue(merge_buttons.top_button.isHidden())
                self.assertTrue(merge_buttons.bottom_button.isHidden())
            finally:
                window.queue_timer.stop()
                window._settings_save_timer.stop()
                window.deleteLater()

    def test_conversion_button_enables_after_target_format_selection(self):
        with tempfile.TemporaryDirectory() as tmp_dir:
            source_docx = os.path.join(tmp_dir, "source.docx")
            second_docx = os.path.join(tmp_dir, "second.docx")
            source_doc = os.path.join(tmp_dir, "source.doc")
            for path in (source_docx, second_docx, source_doc):
                with open(path, "wb") as f:
                    f.write(b"x")

            settings_path = os.path.join(tmp_dir, "settings.json")
            with (
                patch(
                    "app.ui.settings.bindings.get_settings_file_path",
                    return_value=settings_path,
                ),
                patch.object(MultiforaMainWindow, "create_ipc_server", return_value=None),
            ):
                window = MultiforaMainWindow()

            try:
                window.files = [FileItem(source_docx), FileItem(second_docx), FileItem(source_doc)]
                window.update_file_list()
                self.assertFalse(window.list_files.selectionModel().hasSelection())

                window.convert_file_type_combo.setCurrentText("Документы")
                source_combo = window.from_convert_combo
                target_combo = window.to_convert_combo
                self.assertEqual(source_combo.currentIndex(), -1)
                self.assertEqual(source_combo.text(), "Выберите формат")
                self.assertFalse(target_combo.isEnabled())
                self.assertNotIn("Выберите формат", [action.text() for action in source_combo.menu().actions()])
                self.assertNotIn(
                    "Любой поддерживаемый документ", [action.text() for action in source_combo.menu().actions()]
                )
                source_combo.menu().actions()[0].trigger()
                self.assertEqual(source_combo.currentText(), "DOC")
                self.assertTrue(target_combo.isEnabled())
                self.assertEqual(target_combo.text(), "Выберите формат")
                self.assertNotIn("Выберите формат", [action.text() for action in target_combo.menu().actions()])
                target_combo.menu().actions()[0].trigger()
                self.assertEqual(target_combo.currentText(), "DOCX")
                self.assertTrue(window.btn_convert.isEnabled())

                window.from_convert_combo.setCurrentText("DOCX")
                window.to_convert_combo.setCurrentText("PDF")

                self.assertTrue(window.btn_convert.isEnabled())
                self.assertEqual(target_combo.findText("SVG"), -1)
                self.assertEqual(target_combo.findText("DOCX"), -1)
                with patch("app.ui.operations.conversion.actions.QMessageBox.warning") as warning:
                    self.assertFalse(window._validate_conversion_selection("Документы", "DOCX", "SVG"))
                self.assertIn("DOCX → SVG", warning.call_args.args[-1])
                conversion_files = window._collect_compatible_conversion_files("Документы", "DOCX", "PDF")
                self.assertEqual(
                    [item.path for item in conversion_files],
                    [source_docx, second_docx],
                )
                window.list_files.select_paths([source_docx])
                selected_conversion_files = window._collect_compatible_conversion_files("Документы", "DOCX", "PDF")
                self.assertEqual(
                    [item.path for item in selected_conversion_files],
                    [source_docx],
                )
                window.convert_file_type_combo.setCurrentText("Документы")
                window.from_convert_combo.setCurrentText("DOCX")
                window.to_convert_combo.setCurrentText("PDF")
                window.operations_tab_bar.setCurrentIndex(1)
                self.assertIs(window.operations_stack.currentWidget(), window.conversion_panel)
                self.assertTrue(window.queue_summary.rename_status_group.isHidden())
                self.assertIs(window.operation_result_panel.launch_stack.currentWidget(), window.btn_convert)
                self.assertEqual(window.combo_conversion_output_mode.currentData(), "ask")
                self.assertTrue(window.conversion_output_path_section.isHidden())
                model = window.list_files.model()
                active_preview = model.preview_for(window.files[0])
                inactive_preview = model.preview_for(window.files[1])
                self.assertEqual(active_preview.preview_name, "source.pdf")
                self.assertEqual(active_preview.preview_folder, "Будет выбрана при запуске")
                self.assertEqual(inactive_preview.preview_name, "second.docx")
                self.assertEqual(inactive_preview.preview_folder, tmp_dir)

                conversion_choices = window.combo_conversion_output_mode.menu().actions()
                self.assertEqual(
                    [action.text() for action in conversion_choices],
                    ["Спрашивать", "Рядом с исходными", "В подпапку «Конвертированные»", "В другую папку"],
                )
                window.show()
                QApplication.processEvents()
                compact_height = window.operations_stack.height()
                conversion_choices[-1].trigger()
                self.assertEqual(window.combo_conversion_output_mode.currentData(), "custom")
                self.assertFalse(window.conversion_output_path_section.isHidden())
                self.assertTrue(window.input_conversion_output_path.isEnabled())
                self.assertTrue(window.btn_select_conversion_output_folder.isEnabled())
                self.assertFalse(window.btn_convert.isEnabled())
                self.assertEqual(active_preview.preview_folder, "Выберите папку сохранения")
                animation = window.conversion_output_path_section._reveal_animation
                animation.setCurrentTime(animation.duration() // 2)
                QTest.qWait(20)
                intermediate_height = window.operations_stack.height()
                animation.setCurrentTime(animation.duration())
                QTest.qWait(20)
                self.assertLess(compact_height, intermediate_height)
                self.assertLess(intermediate_height, window.operations_stack.height())

                output_folder = os.path.join(tmp_dir, "converted")
                os.mkdir(output_folder)
                window.input_conversion_output_path.setText(output_folder)
                window.update_convert_button_state()
                self.assertTrue(window.btn_convert.isEnabled())
                self.assertEqual(active_preview.preview_folder, output_folder)
                self.assertEqual(inactive_preview.preview_folder, tmp_dir)
                with (
                    patch("app.ui.theme.appearance.show_app_confirmation", return_value=False) as confirm,
                    patch("app.ui.widgets.message_boxes._show_localized_message_box") as warning_dialog,
                    patch.object(window, "_start_operation", return_value=False) as start_operation,
                    patch.object(window, "_show_operation_starting"),
                    patch.object(window, "_schedule_settings_save") as save_settings,
                ):
                    QMessageBox.warning(window, "Проверка", "Предупреждение")
                    warning_dialog.assert_called_once()
                    warning_dialog.reset_mock()
                    window.disable_warning_dialogs_checkbox.setChecked(True)
                    save_settings.assert_called_once_with(notify=True)
                    QMessageBox.warning(window, "Проверка", "Предупреждение")
                    warning_dialog.assert_not_called()
                    self.assertTrue(window.status_bar.isVisible())
                    self.assertEqual(window.status_bar.currentMessage(), "Предупреждение")
                    window.status_bar.clearMessage()
                    self.assertTrue(window.status_bar.isHidden())
                    window.btn_convert.click()
                    self.assertIn("из DOCX в PDF", confirm.call_args.args[2])
                    self.assertIn(output_folder, confirm.call_args.args[2])
                    start_operation.assert_not_called()

                    save_settings.reset_mock()
                    window.skip_copy_confirmations_checkbox.setChecked(True)
                    save_settings.assert_called_once_with(notify=True)
                    window._conversion_category_override = None
                    window.btn_convert.click()
                    confirm.assert_called_once()
                    request, files = start_operation.call_args.args
                    self.assertEqual(request.output_dir, output_folder)
                    self.assertEqual([item.path for item in files], [source_docx])
                    self.assertEqual(window._conversion_category_override, "Документы")

                    self.assertFalse(window.show_russian_message_box("Замена", "Заменить файлы?", destructive=True))
                    self.assertEqual(confirm.call_count, 2)
                with patch.object(window, "_operation_is_running", return_value=True):
                    window._refresh_launch_button_states()
                self.assertFalse(window.btn_convert.isEnabled())
                window._on_operation_thread_finished()
                self.assertTrue(window.btn_convert.isEnabled())

                window.from_convert_combo.setCurrentText("PDF")
                self.assertEqual(window.from_convert_combo.currentText(), "PDF")
                self.assertEqual(window.list_files.model().rowCount(), 0)
                self.assertFalse(window.list_files.isHidden())
                self.assertTrue(window.list_files.viewport().acceptDrops())
                self.assertTrue(window.drop_zone_controls.isHidden())
                self.assertFalse(window.btn_convert.isEnabled())

                window.input_search.setText("нет такого файла")
                window.from_convert_combo.setCurrentText("DOCX")
                self.assertEqual(window.list_files.model().rowCount(), 0)
                self.assertFalse(window.drop_zone_controls.isHidden())
                self.assertEqual(window.drop_zone_controls.drop_zone_hint_label.text(), "Ничего не найдено")
                window.input_search.clear()
                window.operations_tab_bar.setCurrentIndex(0)
                self.assertEqual(window.list_files.model().rowCount(), 3)
            finally:
                if hasattr(window, "queue_timer"):
                    window.queue_timer.stop()
                if hasattr(window, "_settings_save_timer"):
                    window._settings_save_timer.stop()
                window.deleteLater()

    def test_pdf_to_docx_warns_about_layout_when_confirmations_are_disabled(self):
        with tempfile.TemporaryDirectory() as tmp_dir:
            source = Path(tmp_dir) / "source.pdf"
            source.touch()
            settings_path = os.path.join(tmp_dir, "settings.json")
            with (
                patch("app.ui.settings.bindings.get_settings_file_path", return_value=settings_path),
                patch.object(MultiforaMainWindow, "create_ipc_server", return_value=None),
            ):
                window = MultiforaMainWindow()

            try:
                window.files = [FileItem(str(source))]
                window.update_file_list()
                window.operations_tab_bar.setCurrentIndex(1)
                window.convert_file_type_combo.setCurrentText("Документы")
                window.from_convert_combo.setCurrentText("PDF")
                window.to_convert_combo.setCurrentText("DOCX")
                window.combo_conversion_output_mode.menu().actions()[1].trigger()
                window.skip_copy_confirmations_checkbox.setChecked(True)
                self.assertTrue(window.btn_convert.isEnabled())

                with (
                    patch("app.ui.theme.appearance.show_app_confirmation", side_effect=[False, True]) as confirm,
                    patch.object(window, "_start_operation", return_value=False) as start_operation,
                    patch.object(window, "_show_operation_starting"),
                ):
                    window.btn_convert.click()
                    self.assertIn("часть оформления может потеряться", confirm.call_args.args[2])
                    self.assertEqual(confirm.call_args.kwargs["icon"], QMessageBox.Icon.Warning)
                    self.assertTrue(confirm.call_args.kwargs["default_no"])
                    start_operation.assert_not_called()

                    window.btn_convert.click()
                    start_operation.assert_called_once()
                    request, files = start_operation.call_args.args
                    self.assertEqual((request.source_format, request.target_format), ("PDF", "DOCX"))
                    self.assertEqual([item.path for item in files], [str(source)])
            finally:
                window.deleteLater()

    @patch("app.ui.operations.merge.panel.bridge.available", return_value=False)
    def test_merge_button_follows_detected_format(self, _available):
        with tempfile.TemporaryDirectory() as tmp_dir:
            pdf_paths = [os.path.join(tmp_dir, name) for name in ("first.pdf", "second.pdf")]
            for path in pdf_paths:
                with open(path, "wb") as stream:
                    stream.write(b"pdf")

            settings_path = os.path.join(tmp_dir, "settings.json")
            with (
                patch(
                    "app.ui.settings.bindings.get_settings_file_path",
                    return_value=settings_path,
                ),
                patch.object(MultiforaMainWindow, "create_ipc_server", return_value=None),
            ):
                window = MultiforaMainWindow()

            try:
                self.assertEqual(window.btn_merge.property("buttonVariant"), "primary")
                self.assertFalse(window.btn_merge.isEnabled())
                bar = window.operations_tab_bar
                rename_index = bar.currentIndex()
                merge_index = next(index for index in range(bar.count()) if bar.tabData(index) == "merge")
                window.show()
                bar.setCurrentIndex(merge_index)
                QApplication.processEvents()
                panel = window.merge_pages_panel
                self.assertIsNone(panel.preview_body.findChild(QLabel, "merge_pages_header"))
                self.assertTrue(window.ribbon_panel.isHidden())
                self.assertFalse(window.list_files.isVisible())
                self.assertEqual(window.files_panel.layout().contentsMargins().left(), 0)
                self.assertIn("border: none", window.files_panel.styleSheet())
                drop_zone = window.drop_zone_controls
                drop_zone_y = drop_zone.mapTo(window.files_panel, drop_zone.rect().topLeft()).y()
                preview_top = panel.preview_area.mapTo(window.files_panel, panel.preview_area.rect().topLeft()).y()
                self.assertGreaterEqual(drop_zone_y, preview_top)
                bar.setCurrentIndex(window._settings_tab_index)
                window.hide_settings_panel()
                self.assertEqual(bar.currentIndex(), merge_index)
                self.assertTrue(window.ribbon_panel.isHidden())
                bar.setCurrentIndex(rename_index)
                self.assertTrue(window.ribbon_panel.isVisible())
                self.assertEqual(window.files_panel.layout().contentsMargins().left(), 1)
                window._toggle_ribbon(rename_index)
                bar.setCurrentIndex(merge_index)
                bar.setCurrentIndex(rename_index)
                self.assertTrue(window.ribbon_panel.isHidden())
                window._toggle_ribbon(rename_index)

                window.files = [FileItem(path) for path in pdf_paths]
                bar.setCurrentIndex(merge_index)
                window.update_file_list()
                self.assertTrue(window.btn_merge.isEnabled())
                self.assertEqual(panel.sources.count(), len(pdf_paths))
                panel.sources.item(0).setCheckState(Qt.CheckState.Checked)
                self.assertEqual(window.list_files.checked_file_items(), [window.files[0]])
                self.assertFalse(window.btn_merge.isEnabled())
                panel.sources.item(0).setCheckState(Qt.CheckState.Unchecked)
                self.assertTrue(window.btn_merge.isEnabled())

                docx_paths = [os.path.join(tmp_dir, name) for name in ("first.docx", "second.docx")]
                for path in docx_paths:
                    with open(path, "wb") as stream:
                        stream.write(b"docx")
                window.files = [FileItem(path) for path in docx_paths]
                window.update_file_list()
                self.assertTrue(window.btn_merge.isEnabled())
            finally:
                if hasattr(window, "queue_timer"):
                    window.queue_timer.stop()
                if hasattr(window, "_settings_save_timer"):
                    window._settings_save_timer.stop()
                window.deleteLater()

    def test_compression_modes_share_the_card_background(self):
        with (
            patch.object(MultiforaMainWindow, "create_ipc_server"),
            patch.object(MultiforaMainWindow, "init_logging"),
            patch.object(MultiforaMainWindow, "load_settings"),
            patch.object(MultiforaMainWindow, "save_settings"),
            patch.object(MultiforaMainWindow, "process_startup_queue"),
        ):
            window = MultiforaMainWindow()
            try:
                window.show()
                tabs = window.operations_tab_bar
                tabs.setCurrentIndex(next(index for index in range(tabs.count()) if tabs.tabData(index) == "compress"))
                card = window.operations_stack.currentWidget().findChild(QFrame, "operation_options")
                modes = window.combo_compress_type
                for theme in ("dark", "light"):
                    window.apply_theme_mode(theme)
                    for mode in ("image", "pdf"):
                        with self.subTest(theme=theme, mode=mode):
                            modes.setCurrentIndex(modes.findData(mode))
                            QApplication.processEvents()
                            page = window.compress_mode_stack.currentWidget()
                            image = card.grab().toImage()
                            scale = image.devicePixelRatio()
                            for x in (2, page.width() - 3):
                                point = page.mapTo(card, QPoint(x, 1))
                                color = image.pixelColor(round(point.x() * scale), round(point.y() * scale))
                                self.assertEqual(color.name(), standard_palette(theme)["bg"])
            finally:
                window.queue_timer.stop()
                window._settings_save_timer.stop()
                window.deleteLater()

    def test_compression_type_follows_selected_files(self):
        with tempfile.TemporaryDirectory() as tmp_dir:
            image_path = os.path.join(tmp_dir, "photo.png")
            jpeg_path = os.path.join(tmp_dir, "photo.jpg")
            pdf_path = os.path.join(tmp_dir, "document.pdf")
            presentation_path = os.path.join(tmp_dir, "slides.pptx")
            for path in (image_path, jpeg_path, pdf_path, presentation_path):
                with open(path, "wb") as stream:
                    stream.write(b"test")

            settings_path = os.path.join(tmp_dir, "settings.json")
            with (
                patch(
                    "app.ui.settings.bindings.get_settings_file_path",
                    return_value=settings_path,
                ),
                patch.object(MultiforaMainWindow, "create_ipc_server", return_value=None),
            ):
                window = MultiforaMainWindow()

            try:
                presentation = FileItem(presentation_path)
                window.files = [presentation]
                window.update_file_list()
                tab = window.operations_tab_bar
                tab.setCurrentIndex(next(index for index in range(tab.count()) if tab.tabData(index) == "compress"))
                compression_type = window.combo_compress_type
                self.assertEqual(
                    [button.text() for button in compression_type.findChildren(QPushButton, "choice_button")],
                    ["Изображения", "PDF документы"],
                )
                self.assertEqual(window.compress_mode_stack.count(), 2)
                self.assertFalse(window.btn_compress.isEnabled())
                preview = window.list_files.model().preview_for(presentation)
                self.assertEqual(preview.preview_name, "slides.pptx")
                self.assertGreaterEqual(window.convert_file_type_combo.findText("Презентации"), 0)

                window.files = [FileItem(image_path), FileItem(pdf_path), presentation]
                window.update_file_list()
                compression_type.setCurrentIndex(compression_type.findData("image"))
                window._update_compress_button()
                self.assertTrue(window.btn_compress.isEnabled())
                window.show()
                window.resize(900, 600)
                QApplication.processEvents()
                compression_page = window.operations_stack.currentWidget()
                image_output = window.image_output_path_section.mode_selector
                self.assertEqual(
                    [action.text() for action in image_output.menu().actions()],
                    ["Заменить исходные", "Рядом с исходными", "В другую папку"],
                )
                image_controls = (compression_type, window.image_compression_method, image_output)
                self.assertEqual(
                    len({control.mapTo(compression_page, control.rect().topLeft()).y() for control in image_controls}),
                    1,
                )
                image_output_geometry = (
                    image_output.mapTo(compression_page, image_output.rect().topLeft()),
                    image_output.size(),
                )
                self.assertIs(window.image_compression_method.currentWidget(), window.image_optimization_method)
                self.assertTrue(window.image_optimization_method.isReadOnly())
                compression_worker = Mock()
                compression_worker.isRunning.return_value = False
                with (
                    patch("app.workers.craft_worker.CraftWorker", return_value=compression_worker) as worker_factory,
                    patch.object(window, "show_russian_message_box", return_value=True),
                ):
                    window.compress_files()
                worker_factory.assert_called_once()
                request, compressed_files = worker_factory.call_args.args
                self.assertIsInstance(request, CompressionRequest)
                self.assertEqual(request.compression_type, "image")
                self.assertEqual([item.path for item in compressed_files], [image_path])
                compression_worker.start.assert_called_once_with()

                window.list_files.select_paths([pdf_path])
                window.on_file_selection_changed()
                self.assertEqual(compression_type.currentData(), "pdf")
                self.assertIs(window.compress_mode_stack.currentWidget(), window.pdf_mode_widget)
                pdf_method = window.combo_pdf_method
                self.assertEqual(pdf_method.currentData(), "auto")
                method_buttons = pdf_method.findChildren(QPushButton, "choice_button")
                self.assertEqual(
                    [button.text() for button in method_buttons], ["Авто", "Максимум", "Качество", "Оптимизация"]
                )
                maximum = method_buttons[pdf_method.findData("max")]
                self.assertEqual(maximum.toolTip(), "Максимальное сжатие")
                QTest.mouseClick(maximum, Qt.MouseButton.LeftButton)
                self.assertEqual(pdf_method.currentData(), "max")
                QApplication.processEvents()
                pdf_output = window.pdf_output_path_section
                selector = pdf_output.mode_selector
                pdf_controls = (compression_type, window.combo_pdf_method, selector)
                self.assertEqual(
                    len({control.mapTo(compression_page, control.rect().topLeft()).y() for control in pdf_controls}),
                    1,
                )
                self.assertEqual(
                    (selector.mapTo(compression_page, selector.rect().topLeft()), selector.size()),
                    image_output_geometry,
                )
                selector.menu().actions()[selector.findData("custom")].trigger()
                self.assertFalse(window.btn_compress.isEnabled())
                pdf_animation = pdf_output._reveal_animation
                pdf_animation.setCurrentTime(pdf_animation.duration())
                QApplication.processEvents()
                self.assertEqual(pdf_output.width(), compression_page.row.geometry().width())
                pdf_output.path_input.setText(tmp_dir)
                self.assertTrue(window.btn_compress.isEnabled())
                pdf_item = next(item for item in window.files if item.path == pdf_path)
                self.assertEqual(window.list_files.model().preview_for(pdf_item).preview_folder, tmp_dir)
                with (
                    patch.object(window, "_start_operation", return_value=False) as start_operation,
                    patch.object(window, "show_russian_message_box", return_value=True),
                ):
                    window.compress_files()
                pdf_request, pdf_files = start_operation.call_args.args
                self.assertEqual(pdf_request.pdf_method, "max")
                self.assertEqual(pdf_request.pdf_output_dir, tmp_dir)
                self.assertFalse(pdf_request.replace_pdf)
                self.assertEqual(pdf_files, [pdf_item])

                window.list_files.clearSelection()
                window.list_files.select_paths([image_path])
                window.on_file_selection_changed()
                self.assertEqual(compression_type.currentData(), "image")
                self.assertEqual(window.combo_image_output_mode.currentData(), "alongside")
                self.assertTrue(window.image_output_path_section.isHidden())
                self.assertTrue(pdf_output.isHidden())
                self.assertFalse(window.input_image_output_path.isEnabled())
                self.assertFalse(window.btn_select_image_output_path.isEnabled())
                self.assertTrue(window.btn_compress.isEnabled())
                QApplication.processEvents()
                compact_stack_height = window.operations_stack.height()

                window.combo_image_output_mode.setCurrentIndex(window.combo_image_output_mode.findData("custom"))
                self.assertTrue(window.input_image_output_path.isEnabled())
                self.assertTrue(window.btn_select_image_output_path.isEnabled())
                self.assertFalse(window.image_output_path_section.isHidden())
                self.assertFalse(window.btn_compress.isEnabled())
                animation = window.image_output_path_section._reveal_animation
                animation.setCurrentTime(animation.duration() // 2)
                QApplication.processEvents()
                intermediate_height = window.operations_stack.height()
                animation.setCurrentTime(animation.duration())
                QApplication.processEvents()
                self.assertGreater(
                    intermediate_height,
                    compact_stack_height,
                )
                self.assertGreater(window.operations_stack.height(), intermediate_height)
                browse_button = window.btn_select_image_output_path
                self.assertEqual(browse_button.width(), window.btn_select_conversion_output_folder.sizeHint().width())
                self.assertGreater(window.input_image_output_path.width(), browse_button.width())
                self.assertEqual(
                    window.image_output_path_section.width(),
                    compression_page.row.geometry().width(),
                )

                image_folder = os.path.join(tmp_dir, "image-output")
                os.mkdir(image_folder)
                image_output_field = window.image_output_path_section
                window.input_image_output_path.setText(image_folder)
                compression_type.setCurrentIndex(compression_type.findData("pdf"))
                self.assertTrue(image_output_field.isHidden())
                self.assertFalse(pdf_output.isHidden())
                self.assertEqual((pdf_output.mode, pdf_output.path), ("custom", tmp_dir))
                compression_type.setCurrentIndex(compression_type.findData("image"))
                self.assertTrue(pdf_output.isHidden())
                self.assertFalse(image_output_field.isHidden())
                self.assertEqual((image_output_field.mode, image_output_field.path), ("custom", image_folder))
                self.assertTrue(window.btn_compress.isEnabled())
                image_mode = window.combo_image_output_mode
                image_mode.setCurrentIndex(image_mode.findData("alongside"))
                animation.setCurrentTime(animation.duration() // 2)
                closing_height = animation.currentValue()
                self.assertGreater(closing_height, 0)
                self.assertLess(closing_height, animation.startValue())
                image_mode.setCurrentIndex(image_mode.findData("custom"))
                self.assertEqual(animation.startValue(), closing_height)
                animation.setCurrentTime(animation.duration())
                image_mode.setCurrentIndex(image_mode.findData("alongside"))
                animation.setCurrentTime(animation.duration())
                self.assertTrue(window.image_output_path_section.isHidden())
                QApplication.processEvents()
                self.assertEqual(window.operations_stack.height(), compact_stack_height)

                window.files = [FileItem(jpeg_path)]
                window.update_file_list()
                self.assertIs(window.image_compression_method.currentWidget(), window.combo_compression_level)
                window.combo_compression_level.setCurrentIndex(window.combo_compression_level.findData(65))
                self.assertEqual(window.combo_compression_level.currentData(), 65)

                window.files = []
                window.update_file_list()
                self.assertFalse(window.btn_compress.isEnabled())
            finally:
                if hasattr(window, "queue_timer"):
                    window.queue_timer.stop()
                if hasattr(window, "_settings_save_timer"):
                    window._settings_save_timer.stop()
                window.deleteLater()

    def test_numbering_continues_across_folders(self):
        with tempfile.TemporaryDirectory() as tmp_dir:
            folders = [os.path.join(tmp_dir, name) for name in ("first", "second")]
            for folder in folders:
                os.makedirs(folder)
            paths = []
            for folder in folders:
                for name in ("a.docx", "b.docx"):
                    path = os.path.join(folder, name)
                    with open(path, "wb") as stream:
                        stream.write(b"test")
                    paths.append(path)

            settings_path = os.path.join(tmp_dir, "settings.json")
            with (
                patch(
                    "app.ui.settings.bindings.get_settings_file_path",
                    return_value=settings_path,
                ),
                patch.object(MultiforaMainWindow, "create_ipc_server", return_value=None),
            ):
                window = MultiforaMainWindow()

            try:
                window.files = [FileItem(path) for path in paths]
                window.update_file_list()
                window.show()
                self.assertTrue(window.template_numbering_mode_field.isHidden())
                window.combo_templates.setCurrentText("Нумерация")
                QApplication.processEvents()
                rule = window.combo_templates
                mode = window.template_numbering_mode_field
                buttons = mode.findChildren(QPushButton, "choice_button")
                page = window.operations_stack.currentWidget()
                rule_pos = rule.mapTo(page, rule.rect().topLeft())
                mode_pos = mode.mapTo(page, mode.rect().topLeft())
                self.assertTrue(mode.isVisible())
                self.assertEqual(mode_pos.x(), rule_pos.x())
                self.assertEqual(mode.width(), rule.width())
                self.assertGreater(mode_pos.y(), rule_pos.y() + rule.height())
                self.assertEqual([button.text() for button in buttons], ["Простая", "С префиксом", "С датой"])
                self.assertLessEqual(max(b.width() for b in buttons) - min(b.width() for b in buttons), 1)
                self.assertEqual(
                    [right.x() - left.x() - left.width() for left, right in pairwise(buttons)],
                    [0, 0],
                )
                self.assertTrue(buttons[0].isChecked())
                start = window.template_num_start
                self.assertEqual(start.visibleRegion().boundingRect().height(), start.height())
                QTest.mouseClick(buttons[1], Qt.MouseButton.LeftButton)
                animation = mode._selection_animation
                animation.setCurrentTime(animation.duration() // 2)
                self.assertGreater(mode._selection_position, 0)
                self.assertLess(mode._selection_position, 1)
                self.assertTrue(window.template_prefix_field.isVisible())
                self.assertFalse(window.template_separator_field.isVisible())
                window.template_prefix_text.setText("ПР ")
                window.template_prefix_digits.setValue(1)
                window.refresh_rename_preview()

                self.assertEqual(
                    [window.list_files.model().preview_for(item).preview_name for item in window.files],
                    ["ПР 1.docx", "ПР 2.docx", "ПР 3.docx", "ПР 4.docx"],
                )
                previous_position = mode._selection_position
                QTest.keyClick(buttons[1], Qt.Key.Key_Right)
                self.assertEqual(animation.startValue(), previous_position)
                animation.setCurrentTime(animation.duration())
                self.assertEqual(mode._selection_position, 2)
                self.assertTrue(buttons[2].isChecked())
                self.assertTrue(window.template_date_field.isVisible())
                date = window.template_date_format.findChildren(QPushButton, "choice_button")[1]
                QTest.mouseClick(date, Qt.MouseButton.LeftButton)
                self.assertEqual(window.get_current_template_data()["date_format"], 1)
                window.combo_templates.setCurrentText("Добавить текст")
                self.assertFalse(mode.isVisible())
                end = window.template_add_position.findChildren(QPushButton, "choice_button")[1]
                QTest.mouseClick(end, Qt.MouseButton.LeftButton)
                self.assertEqual(window.get_current_template_data()["position"], "end")

                window.combo_templates.setCurrentText("Удалить символы")
                QApplication.processEvents()
                controls = [rule, window.template_remove_position, window.template_remove_count]
                rects = [
                    control.rect().translated(control.mapTo(page, control.rect().topLeft())) for control in controls
                ]
                divider = window.template_params_divider
                self.assertTrue(divider.isVisible())
                self.assertEqual(divider.width(), 1)
                self.assertEqual(
                    [right.x() - left.x() - left.width() for left, right in pairwise(rects)],
                    [2 * SPACE_MD + divider.width(), SPACE_MD],
                )

                window.combo_templates.setCurrentText("Нумерация")
                self.assertTrue(mode.isVisible())
                self.assertEqual(window.get_numbering_mode(), "Простая нумерация")
                window.set_numbering_mode("Нумерация с датой")
                self.assertTrue(buttons[2].isChecked())
            finally:
                if hasattr(window, "queue_timer"):
                    window.queue_timer.stop()
                if hasattr(window, "_settings_save_timer"):
                    window._settings_save_timer.stop()
                window.deleteLater()

    def test_template_library_and_current_rules(
        self,
    ):
        with tempfile.TemporaryDirectory() as tmp_dir:
            settings_path = os.path.join(tmp_dir, "settings.json")
            with open(settings_path, "w", encoding="utf-8") as stream:
                json.dump(
                    {
                        "template_session": {
                            "selected_template": "Пользовательский шаблон",
                            "template_data": {"template": "черновик_{name}"},
                        },
                        "custom_templates": {
                            "Старый шаблон": {"data": {"template": "кадр_{num:04d,start=10}_{name}.{ext}"}},
                            "Старый суффикс": {"type": "Добавить текст в конец", "data": {"suffix": "_готово"}},
                        },
                    },
                    stream,
                    ensure_ascii=False,
                )
            with (
                patch(
                    "app.ui.settings.bindings.get_settings_file_path",
                    return_value=settings_path,
                ),
                patch.object(MultiforaMainWindow, "create_ipc_server", return_value=None),
            ):
                window = MultiforaMainWindow()

            try:
                self.assertEqual(window.combo_templates.currentText(), "Пользовательский шаблон")
                self.assertEqual(window.template_custom.text(), "черновик_{name}")
                self.assertFalse(window.btn_apply_rename.isEnabled())
                source = os.path.join(tmp_dir, "IMG_0042.JPG")
                with open(source, "wb") as stream:
                    stream.write(b"not-an-image")
                window.files = [FileItem(source)]
                window.update_file_list()
                preview = window.list_files.model().preview_for(window.files[0])
                self.assertEqual(preview.preview_name, "черновик_IMG_0042.JPG")
                self.assertTrue(window.load_template("Старый шаблон"))
                self.assertEqual(preview.preview_name, "кадр_0010_IMG_0042.JPG")
                editor = window.template_params_layout.itemAt(0).widget()
                self.assertTrue(editor.layout().itemAt(0).widget().isAncestorOf(window.template_custom))
                actions = editor.layout().itemAt(1).layout()
                self.assertIs(actions.itemAt(0).widget(), window.btn_save_template)
                self.assertIs(actions.itemAt(1).widget(), window.btn_manage_templates)
                insert = actions.itemAt(2).widget()
                self.assertEqual(insert.text(), "Вставить поле")
                menu = insert.menu()
                menu.popup(insert.mapToGlobal(insert.rect().bottomLeft()))
                commands = [action for action in menu.actions() if not action.isSeparator()]
                self.assertTrue(all(not action.icon().isNull() for action in commands))
                menu.close()
                window.template_custom.clear()
                commands[0].trigger()
                self.assertEqual(window.template_custom.text(), "{name}")
                window.template_custom.selectAll()
                next(action for action in commands if action.text().endswith("{name:lower}")).trigger()
                self.assertEqual(window.template_custom.text(), "{name:lower}")
                self.assertEqual(preview.preview_name, "img_0042.JPG")
                window.template_custom.setText("{unknown}")
                self.assertFalse(window.btn_apply_rename.isEnabled())
                self.assertEqual(preview.preview_name, "IMG_0042.JPG")
                window.template_custom.setText("архив_{name:lower}")
                with (
                    patch("app.ui.settings.bindings.get_settings_file_path", return_value=settings_path),
                    patch(
                        "app.ui.operations.rename.library.get_russian_text_input",
                        return_value=("Архив", True),
                    ),
                ):
                    window.btn_save_template.click()
                saved = json.loads(Path(settings_path).read_text(encoding="utf-8"))
                self.assertEqual(saved["custom_templates"]["Архив"]["data"], {"template": "архив_{name:lower}"})
                self.assertIn("Старый шаблон", saved["custom_templates"])
                self.assertTrue(window.load_template("Старый суффикс"))
                self.assertEqual(preview.preview_name, "IMG_0042_готово.JPG")

                def apply_saved_template(dialog):
                    listing = dialog.findChild(QListWidget)
                    selected = listing.findItems("Архив", Qt.MatchFlag.MatchExactly)[0]
                    listing.setCurrentItem(selected)
                    button = next(
                        button for button in dialog.findChildren(QPushButton) if button.text() == "Применить (Enter)"
                    )
                    button.click()
                    return dialog.result()

                with patch.object(QDialog, "exec", new=apply_saved_template):
                    window.btn_manage_templates.click()
                self.assertEqual(preview.preview_name, "архив_img_0042.JPG")

                export_path = str(Path(tmp_dir) / "templates.json")
                with (
                    patch("app.ui.settings.bindings.get_settings_file_path", return_value=settings_path),
                    patch(
                        "app.ui.operations.rename.library.QFileDialog.getSaveFileName",
                        return_value=(export_path, ""),
                    ),
                    patch(
                        "app.ui.operations.rename.library.QFileDialog.getOpenFileName",
                        return_value=(export_path, ""),
                    ),
                ):
                    window.export_templates(window)
                    self.assertTrue(window.import_templates(window))
                    window.custom_templates.clear()
                    window.load_settings()
                reloaded = json.loads(Path(settings_path).read_text(encoding="utf-8"))["custom_templates"]
                self.assertEqual(reloaded["Архив"], reloaded["Архив (2)"])
                self.assertEqual(window.custom_templates, reloaded)

                previous_rule = window.combo_templates.currentText()
                for removed_rule in ("Выбрать правило", "Регулярное выражение"):
                    with self.subTest(rule=removed_rule):
                        self.assertEqual(window.combo_templates.findText(removed_rule), -1)
                        window.restore_template_session_state({"selected_template": removed_rule})
                        self.assertEqual(window.combo_templates.currentText(), previous_rule)

                for old_rule, key, position, preview in (
                    ("Добавить текст в начало", "prefix", "start", "_готовоIMG_0042.JPG"),
                    ("Добавить текст в конец", "suffix", "end", "IMG_0042_готово.JPG"),
                ):
                    with self.subTest(rule=old_rule):
                        self.assertEqual(window.combo_templates.findText(old_rule), -1)
                        window.restore_template_session_state(
                            {
                                "selected_template": old_rule,
                                "template_data": {key: "_готово"},
                            }
                        )
                        self.assertEqual(
                            window.get_template_session_state(),
                            {
                                "selected_template": "Добавить текст",
                                "template_data": {"position": position, "text": "_готово"},
                            },
                        )
                        self.assertEqual(window.list_files.model().preview_for(window.files[0]).preview_name, preview)

                window.template_add_position.setCurrentText("В начало")
                self.assertEqual(
                    window.list_files.model().preview_for(window.files[0]).preview_name,
                    "_готовоIMG_0042.JPG",
                )

                window.combo_templates.setCurrentText("Изменить регистр")
                case_mode = window.template_case_mode
                self.assertEqual(case_mode.currentData(), "lower")
                self.assertEqual(window.list_files.model().preview_for(window.files[0]).preview_name, "img_0042.JPG")
                buttons = case_mode.findChildren(QPushButton, "choice_button")
                self.assertEqual(len(buttons), 5)
                self.assertEqual(window.combo_templates.font().pixelSize(), BODY_PX)
                for button, mode in zip(buttons, ("lower", "upper", "title", "sentence", "swap"), strict=True):
                    button.ensurePolished()
                    self.assertEqual(button.font().pixelSize(), BODY_PX)
                    button.click()
                    self.assertEqual(window.get_template_session_state()["template_data"]["case_mode"], mode)
                window.restore_template_session_state(
                    {
                        "selected_template": "Изменить регистр",
                        "template_data": {"case_mode": "title"},
                    }
                )
                self.assertEqual(window.template_case_mode.currentData(), "title")
                self.assertEqual(window.list_files.model().preview_for(window.files[0]).preview_name, "Img_0042.JPG")

                for rule in RENAME_RULES:
                    with self.subTest(rule=rule):
                        window.combo_templates.setCurrentText(rule)
                        editor = window.template_params_layout.itemAt(0).widget()
                        labels = {button.text() for button in editor.findChildren(QPushButton)}
                        for label in ("Сохранить", "Шаблоны", "Вставить поле"):
                            self.assertEqual(label in labels, rule == CUSTOM_RENAME_RULE)

                self.assertFalse(hasattr(window, "rename_conflict_policy"))
                self.assertFalse(hasattr(window, "rename_folder_mode_combo"))
                self.assertFalse(hasattr(window, "rename_numbering_scope_combo"))
                self.assertIsNotNone(window.queue_summary.rename_validation_label)
                self.assertFalse(hasattr(window, "operation_profile_combo"))
            finally:
                if hasattr(window, "queue_timer"):
                    window.queue_timer.stop()
                if hasattr(window, "_settings_save_timer"):
                    window._settings_save_timer.stop()
                window.deleteLater()

    def test_ipc_paths_are_batched_before_adding(self):
        with tempfile.TemporaryDirectory() as tmp_dir:
            settings_path = os.path.join(tmp_dir, "settings.json")
            with (
                patch(
                    "app.ui.settings.bindings.get_settings_file_path",
                    return_value=settings_path,
                ),
                patch.object(MultiforaMainWindow, "create_ipc_server", return_value=None),
            ):
                window = MultiforaMainWindow()

            try:
                with (
                    patch.object(window, "_add_files_with_source_message") as add_files,
                    patch.object(window, "_bring_main_window_to_front") as bring_to_front,
                ):
                    window._ipc_file_server = LocalFileServer(window.log_event, window)
                    window._ipc_file_server.files_queued.connect(window._bring_main_window_to_front)
                    window._ipc_file_server.files_received.connect(window._receive_ipc_batch)
                    window.add_files_from_ipc([r"C:\first"])
                    window.add_files_from_ipc([r"C:\second"])

                    add_files.assert_not_called()
                    window._ipc_file_server.flush()

                add_files.assert_called_once_with([r"C:\first", r"C:\second"], "через контекстное меню")
                self.assertEqual(bring_to_front.call_count, 2)
            finally:
                window._ipc_file_server.close()
                if hasattr(window, "queue_timer"):
                    window.queue_timer.stop()
                if hasattr(window, "_settings_save_timer"):
                    window._settings_save_timer.stop()
                window.deleteLater()


if __name__ == "__main__":
    unittest.main()
