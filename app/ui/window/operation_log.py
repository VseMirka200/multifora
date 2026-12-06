import os
from datetime import datetime

from PySide6.QtCore import Qt
from PySide6.QtGui import QAction
from PySide6.QtWidgets import (
    QAbstractButton,
    QCheckBox,
    QComboBox,
    QDialog,
    QFileDialog,
    QHBoxLayout,
    QLineEdit,
    QMessageBox,
    QPlainTextEdit,
    QPushButton,
    QSpinBox,
    QTabBar,
    QVBoxLayout,
    QWidget,
)

from app.infrastructure.app_data import (
    LOG_DIRECTORY_NAME,
    LOG_FILENAME,
    _get_app_data_dir,
    _log_ignored_error,
    append_log_line,
    format_log_line,
)
from app.ui.theme.control_styles import DIALOG_MARGINS, PAGE_SECTION_SPACING
from app.ui.widgets.buttons import setup_standard_primary_button, setup_standard_secondary_button
from app.ui.widgets.dialogs import (
    add_dialog_divider,
    add_dialog_heading,
    set_dialog_button_shortcut,
    setup_standard_dialog,
)
from app.ui.widgets.fields import MenuLikeComboBox


class LoggingMixin:
    """Запись действий и сообщений, просмотр журнала и сохранение копии."""
    def init_logging(self):
        """Запоминает место хранения журнала и пишет запись о запуске."""
        self._log_file_path = self.get_log_file_path()
        self.log_event("Запуск программы")

    def get_logs_dir(self):
        """Создаёт папку журнала в AppData и переносит старую папку, если она найдена."""
        base_dir = _get_app_data_dir()
        logs_dir = os.path.join(base_dir, LOG_DIRECTORY_NAME)
        legacy_logs_dir = os.path.join(base_dir, "lods")
        try:
            if not os.path.exists(logs_dir) and os.path.isdir(legacy_logs_dir):
                try:
                    os.replace(legacy_logs_dir, logs_dir)
                except Exception as error:
                    _log_ignored_error("LoggingMixin.get_logs_dir", error)
            os.makedirs(logs_dir, exist_ok=True)
        except Exception as error:
            _log_ignored_error("LoggingMixin.get_logs_dir", error)
        return logs_dir

    def get_log_file_path(self):
        """Возвращает полный путь к общему журналу Мультифоры."""
        return os.path.join(self.get_logs_dir(), LOG_FILENAME)

    def _read_operation_log(self):
        logs = ""
        log_path = self._log_file_path or self.get_log_file_path()
        try:
            with open(log_path, encoding="utf-8", errors="replace") as log_file:
                logs = log_file.read().strip()
        except OSError:
            logs = "\n".join(getattr(self, "_log_lines", [])).strip()
        return logs

    def show_operation_log(self):
        """Открывает журнал для просмотра и сохранения копии в выбранный файл."""
        dialog = QDialog(self)
        setup_standard_dialog(dialog, title="Журнал операций", width=760, height=480)
        layout = QVBoxLayout(dialog)
        layout.setContentsMargins(*DIALOG_MARGINS)
        layout.setSpacing(PAGE_SECTION_SPACING)
        add_dialog_heading(layout, "Журнал операций", "Ход операций и сообщения об ошибках")
        viewer = QPlainTextEdit()
        viewer.setObjectName("diagnostic_text")
        viewer.setContextMenuPolicy(Qt.ContextMenuPolicy.NoContextMenu)
        viewer.setReadOnly(True)
        viewer.setPlaceholderText("Журнал пока пуст.")
        viewer.setPlainText(self._read_operation_log())
        layout.addWidget(viewer)
        add_dialog_divider(layout)
        footer = QHBoxLayout()
        footer.addStretch()
        close = QPushButton("Закрыть", dialog)
        set_dialog_button_shortcut(close, "Esc")
        setup_standard_secondary_button(close, expand=False)
        close.clicked.connect(dialog.reject)
        footer.addWidget(close)
        save = QPushButton("Сохранить журнал", dialog)
        set_dialog_button_shortcut(save, "S")
        setup_standard_primary_button(save, expand=False, icon_name="save")
        save.clicked.connect(self.download_logs)
        footer.addWidget(save)
        layout.addLayout(footer)
        dialog.exec()
        dialog.deleteLater()

    def download_logs(self):
        logs = self._read_operation_log()
        if not logs:
            QMessageBox.warning(self, "Логи", "Нет логов для сохранения.")
            return

        timestamp = datetime.now().strftime("%Y-%m-%d_%H-%M-%S")
        file_path, _selected_filter = QFileDialog.getSaveFileName(
            self,
            "Сохранить логи",
            f"multifora_logs_{timestamp}.txt",
            "Текстовые файлы (*.txt)",
        )
        if not file_path:
            return
        if not file_path.lower().endswith(".txt"):
            file_path += ".txt"

        try:
            with open(file_path, "w", encoding="utf-8") as log_export:
                log_export.write(logs + "\n")
            self.status_bar.showMessage(f"Логи сохранены: {file_path}")
        except OSError as error:
            QMessageBox.critical(self, "Ошибка", f"Не удалось сохранить логи: {error}")

    def log_event(self, message: str, level: str = "INFO"):
        if not message:
            return
        line = format_log_line(message, level)
        self._log_lines.append(line)
        if self.max_log_lines and len(self._log_lines) > self.max_log_lines:
            self._log_lines = self._log_lines[-self.max_log_lines :]
        try:
            log_path = self._log_file_path or self.get_log_file_path()
            # Ограничиваем только список в памяти. В файле могут быть важные записи от Qt и фоновых задач.
            append_log_line(log_path, line)
        except Exception as error:
            _log_ignored_error("LoggingMixin.log_event", error)

    def attach_action_logging(self, root: QWidget | None = None):
        """Подключает логирование пользовательских действий к виджетам."""
        root_widget = root if isinstance(root, QWidget) else self
        widgets = [root_widget]
        try:
            widgets.extend(root_widget.findChildren(QWidget))
        except Exception as error:
            _log_ignored_error("LoggingMixin.attach_action_logging", error)

        for widget in widgets:
            self._attach_widget_logger(widget)

    def _attach_widget_logger(self, widget: QWidget):
        if widget is None:
            return
        if bool(widget.property("_action_logging_attached")):
            return
        if self._should_skip_action_logging(widget):
            return

        widget.setProperty("_action_logging_attached", True)

        try:
            if isinstance(widget, QCheckBox):
                widget.toggled.connect(lambda checked, w=widget: self._log_checkbox_action(w, checked))
                return
            if isinstance(widget, QComboBox):
                widget.setProperty("_last_logged_value", widget.currentText())
                widget.currentTextChanged.connect(lambda text, w=widget: self._log_combo_action(w, text))
                return
            if isinstance(widget, MenuLikeComboBox):
                widget.menu().triggered.connect(lambda action, w=widget: self._log_menu_choice(w, action))
                return
            if isinstance(widget, QLineEdit):
                widget.setProperty("_last_logged_value", widget.text())
                widget.editingFinished.connect(lambda w=widget: self._log_line_edit_action(w))
                return
            if isinstance(widget, QSpinBox):
                widget.setProperty("_last_logged_value", widget.value())
                widget.valueChanged.connect(lambda value, w=widget: self._log_spin_action(w, value))
                return
            if isinstance(widget, QTabBar):
                widget.currentChanged.connect(lambda index, w=widget: self._log_tab_action(w, index))
                return
            if isinstance(widget, QAbstractButton):
                widget.clicked.connect(lambda _checked=False, w=widget: self._log_button_action(w))
                return
        except Exception as error:
            _log_ignored_error("LoggingMixin._attach_widget_logger", error)

    def _should_skip_action_logging(self, widget: QWidget) -> bool:
        return (
            widget is None
            or isinstance(widget, QDialog)
            or getattr(widget, "objectName", lambda: "")() in {"qt_spinbox_lineedit"}
        )

    def _is_action_logging_ready(self) -> bool:
        return bool(getattr(self, "initial_load_complete", False)) and not bool(
            getattr(self, "_suspend_action_logging", False)
        )

    def _normalize_log_value(self, value) -> str:
        text = str(value or "").replace("\n", " ").replace("\r", " ").strip()
        return text[:120]

    def _widget_caption(self, widget: QWidget) -> str:
        if widget is None:
            return "элемент"

        explicit = widget.property("log_label")
        if explicit:
            return str(explicit).strip()

        if isinstance(widget, QAbstractButton):
            text = self._normalize_log_value(widget.text())
            if text:
                return text

        for getter_name in ("placeholderText", "windowTitle", "objectName"):
            getter = getattr(widget, getter_name, None)
            if callable(getter):
                try:
                    value = self._normalize_log_value(getter())
                    if value:
                        return value
                except Exception as error:
                    _log_ignored_error("LoggingMixin._widget_caption", error)

        caption = self._find_caption_in_parent_layout(widget)
        if caption:
            return caption

        return widget.__class__.__name__

    def _find_caption_in_parent_layout(self, widget: QWidget) -> str:
        current = widget
        for _ in range(3):
            parent = current.parentWidget() if hasattr(current, "parentWidget") else None
            if parent is None:
                break
            layout = parent.layout() if hasattr(parent, "layout") else None
            if layout is not None:
                caption = self._find_caption_in_layout(layout, current)
                if caption:
                    return caption
            current = parent
        return ""

    def _find_caption_in_layout(self, layout, target: QWidget) -> str:
        target_index = -1
        for i in range(layout.count()):
            item = layout.itemAt(i)
            if item is None:
                continue
            if item.widget() is target:
                target_index = i
                break
            child_layout = item.layout()
            if child_layout is not None:
                nested = self._find_caption_in_layout(child_layout, target)
                if nested:
                    return nested
        if target_index < 0:
            return ""

        for i in range(target_index - 1, -1, -1):
            item = layout.itemAt(i)
            if item is None:
                continue
            sibling = item.widget()
            if sibling is None:
                continue
            if isinstance(sibling, QAbstractButton):
                continue
            text = self._extract_widget_text(sibling)
            if text:
                return text
        return ""

    def _extract_widget_text(self, widget: QWidget) -> str:
        for attr in ("text", "title", "placeholderText"):
            getter = getattr(widget, attr, None)
            if callable(getter):
                try:
                    value = self._normalize_log_value(getter())
                    if value:
                        return value.rstrip(":")
                except Exception as error:
                    _log_ignored_error("LoggingMixin._extract_widget_text", error)
        return ""

    def _log_button_action(self, widget: QAbstractButton):
        if not self._is_action_logging_ready():
            return
        caption = self._widget_caption(widget)
        if caption:
            self.log_event(f"Нажата кнопка: {caption}")

    def _log_checkbox_action(self, widget: QCheckBox, checked: bool):
        if not self._is_action_logging_ready():
            return
        caption = self._widget_caption(widget)
        state = "включено" if checked else "выключено"
        self.log_event(f"Переключен флажок: {caption} -> {state}")

    def _log_combo_action(self, widget: QComboBox, text: str):
        if not self._is_action_logging_ready():
            return
        value = self._normalize_log_value(text)
        if not value:
            return
        last_value = self._normalize_log_value(widget.property("_last_logged_value"))
        if value == last_value:
            return
        widget.setProperty("_last_logged_value", text)
        caption = self._widget_caption(widget)
        self.log_event(f"Изменен список: {caption} -> {value}")

    def _log_menu_choice(self, widget: MenuLikeComboBox, action: QAction) -> None:
        """Записывает выбор пункта меню. Восстановление настроек сюда не попадает."""
        if not self._is_action_logging_ready():
            return
        caption = widget.accessibleName() or self._find_caption_in_parent_layout(widget) or "Выпадающий список"
        value = self._normalize_log_value(action.property("fullText") or action.text())
        self.log_event(f"Изменен список: {caption} -> {value}")

    def _log_line_edit_action(self, widget: QLineEdit):
        if not self._is_action_logging_ready():
            return
        value = self._normalize_log_value(widget.text())
        last_value = self._normalize_log_value(widget.property("_last_logged_value"))
        if value == last_value:
            return
        widget.setProperty("_last_logged_value", widget.text())
        caption = self._widget_caption(widget)
        self.log_event(f"Изменено поле: {caption} -> {value}")

    def _log_spin_action(self, widget: QSpinBox, value: int):
        if not self._is_action_logging_ready():
            return
        last_value = widget.property("_last_logged_value")
        if last_value == value:
            return
        widget.setProperty("_last_logged_value", value)
        caption = self._widget_caption(widget)
        self.log_event(f"Изменено числовое поле: {caption} -> {value}")

    def _log_tab_action(self, widget: QTabBar, index: int):
        if not self._is_action_logging_ready() or index < 0:
            return
        try:
            caption = self._normalize_log_value(widget.tabText(index))
        except Exception:
            caption = ""
        if caption:
            self.log_event(f"Открыта вкладка: {caption}")
