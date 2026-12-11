from unittest.mock import Mock, patch

from PySide6.QtCore import QItemSelectionModel, QObject, Qt, QTimer, Signal
from PySide6.QtGui import QImage, QKeySequence
from PySide6.QtTest import QTest
from PySide6.QtWidgets import QApplication, QFileDialog, QFrame, QLineEdit, QVBoxLayout, QWidget

from app.domain.file_models import FileItem
from app.domain.operation_requests import MergeRequest
from app.domain.operation_result import CompressionSize, OperationResult
from app.infrastructure.filesystem import file_stamp
from app.infrastructure.ipc_server import LocalFileServer
from app.ui.operations.actions import WorkerOpsMixin
from app.ui.operations.conversion.panel import ConversionPanel
from app.ui.operations.merge.panel import MergePagesPanel
from app.ui.operations.progress import OperationProgressDialog
from app.ui.operations.results import OperationResultPanel
from app.ui.queue.table import FileListWidget
from app.ui.widgets.workspace import FileDropZone, FileQueueSummary
from app.ui.window.main import MultiforaMainWindow
from app.ui.window.ribbon import RibbonNavigation
from app.workers.craft_worker import CraftWorker
from app.workers.operation_worker import OperationWorker


def test_queue_import_uses_default_platform_file_dialogs():
    window = Mock()
    files = ["first.pdf", "second.docx"]
    with (
        patch("app.ui.window.main.QFileDialog.getOpenFileNames", return_value=(files, "")) as open_files,
        patch("app.ui.window.main.QFileDialog.getExistingDirectory", return_value="documents") as open_folder,
    ):
        MultiforaMainWindow.select_files(window)
        window.add_files.assert_called_once_with(files)
        assert open_files.call_args.args[:3] == (window, "Выберите файлы", "")
        assert "*.pdf" in open_files.call_args.args[3]
        assert not open_files.call_args.kwargs

        window.add_files.reset_mock()
        MultiforaMainWindow.select_folder(window)
        open_folder.assert_called_once_with(window, "Выберите папку", options=QFileDialog.Option.ShowDirsOnly)
        window.add_files.assert_called_once_with(["documents"])


def test_ribbon_focus_follows_active_tab_without_stealing_input_focus():
    app = QApplication.instance() or QApplication([])
    host = QWidget()
    layout = QVBoxLayout(host)
    navigation = RibbonNavigation()
    layout.addWidget(navigation)
    field = QLineEdit()
    layout.addWidget(field)
    first = navigation.group.button(navigation.addTab("Переименование"))
    second = navigation.group.button(navigation.addTab("Конвертация"))
    host.show()
    app.processEvents()
    try:
        first.setFocus()
        QTest.mouseClick(second, Qt.MouseButton.LeftButton)
        assert second.isChecked() and second.hasFocus() and not first.hasFocus()
        navigation.setCurrentIndex(0)
        assert first.isChecked() and first.hasFocus()
        QTest.keyClick(first, Qt.Key.Key_Right)
        assert second.isChecked() and second.hasFocus()
        field.setFocus()
        navigation.setCurrentIndex(0)
        assert first.isChecked() and field.hasFocus()
        assert first.focusPolicy() == Qt.FocusPolicy.StrongFocus
        assert second.focusPolicy() == Qt.FocusPolicy.ClickFocus
    finally:
        host.close()
        host.deleteLater()


def test_ipc_authentication_queue_and_close(tmp_path):
    app = QApplication.instance() or QApplication([])
    path = tmp_path / "document.txt"
    path.write_text("data")
    received, queued = [], []
    server = LocalFileServer(Mock())
    server.files_received.connect(received.append)
    server.files_queued.connect(lambda: queued.append(True))
    with patch("app.infrastructure.ipc_server._load_ipc_token", return_value="secret"):
        server._process_ipc_payload(f"TOKEN:wrong\nADD_FILE:{path}".encode())
        server._process_ipc_payload(f"TOKEN:secret\nADD_FILE:{path}\nADD_FILE:{tmp_path / 'missing'}".encode())
    assert received == []
    assert queued == [True]
    server.flush()
    assert received == [[str(path)]]
    server.enqueue([str(path)])
    server.close()
    server.flush()
    assert received == [[str(path)]]
    assert app is not None


def test_worker_cancel_before_and_during_active_action():
    worker = OperationWorker()
    action = Mock()
    worker.request_cancel()
    worker._set_active_cancel_action(action)
    action.assert_called_once_with()
    worker._prepare_operation("test", [])
    assert not worker._should_cancel()
    worker._set_active_cancel_action(action)
    worker.request_cancel()
    assert action.call_count == 2
    worker._clear_active_cancel_action(action)
    worker.request_cancel()
    assert action.call_count == 2


def test_progress_dialog_emits_cancel_and_resets():
    app = QApplication.instance() or QApplication([])
    dialog = OperationProgressDialog(None, "dark")
    cancel = Mock()
    dialog.cancel_requested.connect(cancel)
    dialog.show_progress("Подготовка", indeterminate=True)
    assert dialog.terminal.toPlainText() == "> Подготовка"
    assert dialog.progress_bar.maximum() == 0
    dialog.show_progress("Обработка")
    dialog.progress_bar.setValue(50)
    dialog.cancel_button.click()
    cancel.assert_called_once_with()
    dialog.reset()
    assert dialog.progress_bar.value() == 0
    assert dialog.cancel_button.isHidden()
    assert not dialog.isVisible()
    dialog.deleteLater()
    assert app is not None


def test_operation_terminal_keeps_log_and_clears_it_for_next_operation():
    app = QApplication.instance() or QApplication([])
    dialog = OperationProgressDialog(None, "dark")
    cancel = Mock()
    dialog.cancel_requested.connect(cancel)
    dialog.show_progress("Подготовка конвертации", indeterminate=True)
    dialog.show_progress("Конвертация")
    dialog.set_status("Получено файлов: 2")
    dialog.set_status("1/2: <файл>.png → JPG")
    dialog.apply_theme("light")
    assert dialog.terminal.isVisible()
    assert dialog.terminal.isReadOnly()
    assert dialog.terminal.toPlainText().splitlines() == [
        "> Подготовка конвертации",
        "> Конвертация",
        "> Получено файлов: 2",
        "> 1/2: <файл>.png → JPG",
    ]

    width, height = dialog.width(), dialog.height()
    dialog.set_status("Очень длинное имя файла " * 100)
    app.processEvents()
    assert dialog.width() == width and dialog.height() == height
    assert dialog.terminal.verticalScrollBar().maximum() > 0

    dialog.show_completion("Конвертация завершена")
    assert dialog.terminal.toPlainText().endswith("> Конвертация завершена")
    assert dialog.cancel_button.text() == "Закрыть"
    QTest.keyClick(dialog, Qt.Key.Key_Escape)
    cancel.assert_not_called()
    assert not dialog.isVisible()
    dialog.show_progress("Сжатие")
    assert dialog.terminal.isVisible()
    assert dialog.terminal.toPlainText() == "> Сжатие"
    dialog.show_completion("Сжатие завершено")
    dialog.show_progress("Объединение")
    assert dialog.terminal.toPlainText() == "> Объединение"
    dialog.reset()
    dialog.deleteLater()
    assert app is not None


def test_conversion_panel_emits_changes_without_main_window():
    app = QApplication.instance() or QApplication([])
    panel = ConversionPanel()
    category_changed, folder_requested = Mock(), Mock()
    panel.category_changed.connect(category_changed)
    panel.output_folder_requested.connect(folder_requested)
    panel.convert_file_type_combo.setCurrentIndex(1)
    panel.output_folder.restore("custom", "")
    panel.output_folder.browse_button.click()
    category_changed.assert_called_once_with()
    folder_requested.assert_called_once_with()
    assert not panel.btn_convert.isEnabled()
    assert panel.row.count() == 6
    assert len(panel.findChildren(QFrame, "section_line")) == 2
    assert len(panel.findChildren(QFrame, "operation_options")) == 1
    assert not panel.findChildren(QFrame, "card")
    panel.deleteLater()
    assert app is not None


def test_conversion_fields_keep_geometry_when_menu_values_change():
    app = QApplication.instance() or QApplication([])
    panel = ConversionPanel()
    category = panel.convert_file_type_combo
    source = panel.from_convert_combo
    target = panel.to_convert_combo
    saving = panel.combo_conversion_output_mode
    fields = (category, source, target, saving)
    source.setEnabled(True)
    target.setEnabled(True)
    panel.resize(1200, 160)
    panel.show()
    app.processEvents()
    try:
        for width in (900, 1200):
            source.clear()
            target.clear()
            source.addItem("DOCX")
            target.addItem("PDF")
            category.setCurrentIndex(0)
            saving.setCurrentIndex(saving.findData("ask"))
            panel.resize(width, 160)
            app.processEvents()

            geometries = [(field.mapTo(panel, field.rect().topLeft()), field.size()) for field in fields]
            assert len({point.y() for point, _size in geometries}) == 1
            assert [point.x() for point, _size in geometries] == sorted(point.x() for point, _size in geometries)
            if width == 1200:
                field_widths = [size.width() for _point, size in geometries]
                assert max(field_widths) - min(field_widths) <= 1

            for field, index in zip(fields, (1, 0, 0, saving.findData("alongside")), strict=True):
                field.menu().actions()[index].trigger()
                app.processEvents()
                assert field.currentIndex() == index
                assert [(combo.mapTo(panel, combo.rect().topLeft()), combo.size()) for combo in fields] == geometries
    finally:
        panel.close()
        panel.deleteLater()


def test_output_folder_keeps_previous_path_when_the_dialog_is_cancelled(tmp_path, monkeypatch):
    app = QApplication.instance() or QApplication([])
    panel = ConversionPanel()
    field = panel.output_folder
    field.restore("custom", str(tmp_path))
    changed = Mock()
    field.changed.connect(changed)
    dialog = Mock(return_value="")
    monkeypatch.setattr("app.ui.widgets.output_folder.QFileDialog.getExistingDirectory", dialog)

    assert field.choose(panel, "Папка") == ""
    assert field.mode == "custom"
    assert field.path == str(tmp_path)
    assert dialog.call_args.args[2] == str(tmp_path)
    changed.assert_not_called()
    panel.deleteLater()
    assert app is not None


def test_workspace_widgets_can_update_and_emit_actions_without_the_main_window():
    app = QApplication.instance() or QApplication([])
    surface = QWidget()
    drop_zone = FileDropZone(surface)
    add_files = Mock()
    drop_zone.add_files_requested.connect(add_files)
    drop_zone.show_on(surface, "Добавьте файлы", empty_queue=True, unsupported=False)
    drop_zone.btn_add_files.click()
    add_files.assert_called_once_with()
    assert drop_zone.drop_zone_hint_label.text() == "Добавьте файлы"

    summary = FileQueueSummary()
    summary.set_counts(total_files=3, visible=2, checked_count=1, checked_size=1536, total_size=2 * 1024**2)
    summary.set_batch("1 файл", 512, 0)
    assert summary.label_count.text() == "Видно: 2 из 3"
    assert summary.label_item_size.text() == "Отмечено: 1 · 1,5 КБ"
    assert summary.label_batch.text() == "В работу: 1 файл · 512 Б"
    assert "Всего: 2 МБ" in summary.label_batch.toolTip()
    summary.deleteLater()
    surface.deleteLater()
    assert app is not None


def test_compression_summary_displays_savings_in_megabytes():
    app = QApplication.instance() or QApplication([])
    panel = OperationResultPanel()
    try:
        result = OperationResult(compression_sizes=[CompressionSize("report.pdf", 3 * 1024**2, 1536 * 1024)])
        panel.set_result(result, can_retry=False)
        assert panel.summary.text() == "Экономия 1,5 МБ"
    finally:
        panel.close()
        panel.deleteLater()
        app.processEvents()


def test_result_shortcuts_open_files_folders_and_details(monkeypatch):
    app = QApplication.instance() or QApplication([])
    open_path = Mock()
    show_details = Mock()
    monkeypatch.setattr(OperationResultPanel, "_open_path", open_path)
    monkeypatch.setattr(OperationResultPanel, "_show_details", show_details)
    panel = OperationResultPanel()
    panel.show()
    panel.activateWindow()
    app.processEvents()
    keys = [QKeySequence(f"Ctrl+{index}") for index in (1, 2, 3)]
    try:
        for key in keys:
            QTest.keySequence(panel, key)
        open_path.assert_not_called()
        show_details.assert_not_called()

        result = FileItem("results/first.pdf")
        panel.set_result(OperationResult(new_files=[result]), can_retry=False)
        for key in keys:
            QTest.keySequence(panel, key)
        assert [call.args[0] for call in open_path.call_args_list] == [result.path, result.folder]
        show_details.assert_called_once_with()

        panel.set_result(OperationResult(new_files=[result, FileItem("archive/second.pdf")]), can_retry=False)
        for key, button in zip(keys[:2], panel.action_buttons[:2], strict=True):
            panel.activateWindow()
            app.processEvents()
            menu = button.menu()
            shown = Mock()
            menu.aboutToShow.connect(shown)
            QTimer.singleShot(0, menu.close)
            QTest.keySequence(panel, key)
            assert shown.call_count == 1, button.text()
    finally:
        panel.close()
        panel.deleteLater()
        app.processEvents()


def test_merge_preview_replaces_loading_queue_without_waiting(tmp_path, monkeypatch):
    class Loader(QObject):
        thumbnail = Signal(int, int, QImage)
        failed = Signal(str)
        finished = Signal()

        def __init__(self, paths, parent):
            super().__init__(parent)
            self.paths = paths
            self.start = Mock()
            self.requestInterruption = Mock()
            self.wait = Mock()

    app = QApplication.instance() or QApplication([])
    monkeypatch.setattr("app.ui.operations.merge.panel.ThumbnailLoader", Loader)
    monkeypatch.setattr("app.ui.operations.merge.panel.bridge.available", Mock(return_value=True))
    panel = MergePagesPanel()
    for name in ("old.pdf", "discarded.pdf", "latest.pdf"):
        (tmp_path / name).write_bytes(b"pdf")
    panel.set_files([FileItem(str(tmp_path / "old.pdf"))])
    obsolete = panel.loader
    panel.set_files([FileItem(str(tmp_path / "discarded.pdf"))])
    latest = str(tmp_path / "latest.pdf")
    panel.set_files([FileItem(latest)])
    assert panel.loader is obsolete
    obsolete.requestInterruption.assert_called()
    obsolete.wait.assert_not_called()
    obsolete.thumbnail.emit(0, 0, QImage())
    obsolete.finished.emit()
    app.processEvents()
    assert panel.pages.count() == 0
    loader = panel.loader
    assert loader.paths == [latest]

    with patch.object(panel, "renumber", wraps=panel.renumber) as renumber:
        loader.thumbnail.emit(0, 0, QImage())
        loader.thumbnail.emit(0, 1, QImage())
        loader.finished.emit()
        app.processEvents()
        renumber.assert_not_called()
    assert panel.ready
    assert panel.loader is None
    assert panel.pages.item(1).text() == "2. latest.pdf\nСтраница 2"

    panel.pages.setCurrentRow(0)
    panel.pages.move_current(1)
    assert panel.custom_page_order() == ((0, 1), (0, 0))
    (tmp_path / "latest.pdf").write_bytes(b"updated pdf")
    panel.set_files(panel.files)
    assert panel.page_selection_reset
    assert panel.merge_block_reason()
    assert panel.custom_page_order() == ()
    loader = panel.loader
    (tmp_path / "latest.pdf").unlink()
    panel.set_files(panel.files)
    assert "latest.pdf" in panel.merge_block_reason()
    loader.thumbnail.emit(0, 0, QImage())
    loader.finished.emit()
    app.processEvents()
    assert panel.pages.count() == 0
    panel.deleteLater()


def test_merge_uses_checked_files_in_preview_and_request(tmp_path, monkeypatch):
    class Window(WorkerOpsMixin):
        def _active_operation_id(self):
            return "merge"

        def _operation_start_block_reason(self):
            return ""

    app = QApplication.instance() or QApplication([])
    monkeypatch.setattr("app.ui.operations.merge.panel.bridge.available", Mock(return_value=False))
    window = Window()
    window.list_files = FileListWidget()
    window.merge_pages_panel = MergePagesPanel()
    window.btn_merge = Mock()
    window._ensure_operation_can_start = Mock(return_value=True)
    window._select_merge_output_path_for_format = Mock(return_value=str(tmp_path / "out.pdf"))
    window.show_russian_message_box = Mock(return_value=True)
    window._start_operation = Mock(return_value=False)
    window.files = []
    for name in ("first.pdf", "second.docx", "third.pdf"):
        path = tmp_path / name
        path.write_bytes(b"document")
        window.files.append(FileItem(str(path)))
    window.list_files.set_files(window.files)
    model = window.list_files.model()
    for row in (0, 1):
        model.set_checked(window.files[row], True)
    window.list_files.selectionModel().select(
        model.index(2, 0), QItemSelectionModel.SelectionFlag.Select | QItemSelectionModel.SelectionFlag.Rows
    )

    window._update_merge_button_state()
    window.btn_merge.setEnabled.assert_called_with(True)
    assert window.merge_pages_panel.files == window.files[:2]
    window.merge_files()
    request, files = window._start_operation.call_args.args
    assert request.output_format == "pdf"
    assert files == window.files[:2]

    for file in window.files[:2]:
        model.set_checked(file, False)
    window._get_filtered_files = lambda: window.files[1:]
    window._update_merge_button_state()
    assert window.merge_pages_panel.files == window.files[1:]
    window.list_files.deleteLater()
    window.merge_pages_panel.deleteLater()
    assert app is not None


def test_merge_does_not_publish_if_source_changes_during_cli_call(tmp_path, monkeypatch):
    first, second, dest = (tmp_path / name for name in ("first.pdf", "second.pdf", "out.pdf"))
    first.write_bytes(b"first")
    second.write_bytes(b"second")
    files = [FileItem(str(path)) for path in (first, second)]
    request = MergeRequest("pdf", str(dest), ((1, 0), (0, 0)), tuple(file_stamp(file.path) for file in files))
    worker = CraftWorker(request, files)

    def merge(_engine, _operation, *, output, **_kwargs):
        first.write_bytes(b"updated source")
        with open(output, "wb") as result:
            result.write(b"new pdf")

    monkeypatch.setattr(worker, "_call", merge)
    results = []
    worker.result_ready.connect(results.append)
    worker.run()
    assert not dest.exists()
    assert "first.pdf" in results[0].errors[0]["message"]
    assert second.read_bytes() == b"second"


def test_worker_unhandled_error_emits_one_result():
    class FailingWorker(OperationWorker):
        def _operation_handlers(self):
            def fail():
                raise ValueError("engine failed")

            return {"test": fail}

    worker = FailingWorker()
    worker._prepare_operation("test", [])
    results, errors = [], []
    worker.result_ready.connect(results.append)
    worker.error.connect(errors.append)
    worker.run()
    assert errors == ["engine failed"]
    assert len(results) == 1
    assert results[0].errors == [{"message": "engine failed"}]
