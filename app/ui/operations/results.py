"""Сводка и подробности последней файловой операции."""

import os
from pathlib import Path

from PySide6.QtCore import QStringListModel, Qt, QUrl, Signal
from PySide6.QtGui import QColor, QDesktopServices
from PySide6.QtWidgets import (
    QAbstractItemView,
    QApplication,
    QDialog,
    QFrame,
    QHBoxLayout,
    QHeaderView,
    QLabel,
    QListView,
    QPlainTextEdit,
    QPushButton,
    QStackedWidget,
    QTableWidget,
    QTableWidgetItem,
    QVBoxLayout,
)

from app.domain.operation_result import OperationResult
from app.ui.theme.control_styles import (
    DIALOG_MARGINS,
    FILE_LIST_ROW_HEIGHT,
    MAIN_BUTTON_HEIGHT,
    PAGE_CONTENT_MARGINS,
    PAGE_SECTION_SPACING,
    SPACE_LG,
    SPACE_SM,
)
from app.ui.theme.palette import standard_palette
from app.ui.widgets.buttons import IconButton, setup_standard_action_button, setup_standard_secondary_button
from app.ui.widgets.dialogs import (
    add_dialog_divider,
    add_dialog_heading,
    set_dialog_button_shortcut,
    setup_standard_dialog,
)
from app.ui.widgets.formatting import format_file_size
from app.ui.widgets.menus import StandardPopupMenu, setup_standard_popup_menu
from app.ui.widgets.theme import resolve_widget_theme_mode

_TITLES = {
    "warning": "Завершено с замечаниями",
    "partial": "Обработана часть файлов",
    "failed": "Не удалось выполнить операцию",
    "cancelled": "Операция отменена",
}


class OperationResultPanel(QFrame):
    retry_requested = Signal(object)

    def __init__(self, parent=None):
        super().__init__(parent)
        self.setObjectName("operation_result")
        self.result = OperationResult()
        self.retryable = []
        layout = QVBoxLayout(self)
        layout.setContentsMargins(0, SPACE_LG, 0, 0)
        layout.setSpacing(SPACE_SM)
        self.summary = QLabel()
        self.summary.setWordWrap(True)
        layout.addWidget(self.summary)

        actions = QHBoxLayout()
        actions.setSpacing(PAGE_SECTION_SPACING)
        actions.setAlignment(Qt.AlignmentFlag.AlignVCenter)
        self.open_result = IconButton("Открыть")
        self.open_folder = IconButton("Папка результата")
        for button in (self.open_result, self.open_folder):
            button.clicked.connect(lambda _checked, target=button: self._open_path(target.property("resultPath")))
        self.details = IconButton("Подробности")
        self.details.clicked.connect(self._show_details)
        self.action_buttons = (self.open_result, self.open_folder, self.details)
        for button, key in zip(self.action_buttons, ("Ctrl+1", "Ctrl+2", "Ctrl+3"), strict=True):
            button.setProperty("footerAction", True)
            set_dialog_button_shortcut(button, key)
            setup_standard_action_button(button, variant="command", expand=False)
            button.setFixedHeight(MAIN_BUTTON_HEIGHT)
            actions.addWidget(button)
        actions.addStretch()
        self.launch_stack = QStackedWidget()
        self.launch_stack.setFixedSize(260, MAIN_BUTTON_HEIGHT)
        actions.addWidget(self.launch_stack)
        layout.addLayout(actions)
        self.set_pending("")

    def set_pending(self, message: str):
        self.summary.setVisible(bool(message))
        self.summary.setText(message)
        for button in self.action_buttons:
            button.setEnabled(False)

    def set_result(self, result: OperationResult, *, can_retry: bool):
        self.result = result
        self.retryable = [
            issue for issue in result.errors if can_retry and issue.get("retryable") and issue.get("path")
        ]
        outputs = list(
            dict.fromkeys([item.path for item in result.new_files] + [path for _, path in result.updated_files])
        )
        title = _TITLES.get(result.outcome)
        summary = [title] if title else []
        if result.warnings:
            summary.append(f"Предупреждений {len(result.warnings)}")
        if result.errors:
            summary.append(f"Ошибок {len(result.errors)}")
        if result.compression_sizes:
            saved = sum(size.before - size.after for size in result.compression_sizes)
            summary.append(f"Экономия {format_file_size(saved)}")
        self.summary.setText(" · ".join(summary))
        self.summary.setVisible(bool(summary))
        self._set_path_menu(self.open_result, outputs)
        folders = list(dict.fromkeys(os.path.dirname(path) for path in outputs))
        self._set_path_menu(self.open_folder, folders, folders=True)
        self.details.setEnabled(bool(outputs or result.errors or result.warnings or result.compression_sizes))
        self.show()

    def _set_path_menu(self, button, paths, *, folders=False):
        previous = button.menu()
        if previous is not None:
            button.setMenu(None)
            button.updateGeometry()
            previous.deleteLater()
        button.setEnabled(bool(paths))
        button.setProperty("resultPath", paths[0] if len(paths) == 1 else "")
        if len(paths) <= 1:
            return
        menu = StandardPopupMenu(button)
        menu.setObjectName("menu_like_combo_popup")
        setup_standard_popup_menu(menu)
        menu.setToolTipsVisible(True)
        visible_paths = paths[:12]
        parts = [Path(path).parts for path in visible_paths]
        for index, path in enumerate(visible_paths):
            label = os.path.basename(path)
            if folders and parts[index]:
                for depth in range(1, len(parts[index]) + 1):
                    suffix = parts[index][-depth:]
                    label = os.path.join(*suffix)
                    if all(other[-depth:] != suffix for i, other in enumerate(parts) if i != index):
                        break
            action = menu.add_command(label, icon_name="choose-folder" if folders else "document", tooltip=path)
            action.setData(label)
            action.setToolTip(path)
            action.triggered.connect(lambda _checked, value=path: self._open_path(value))
        if len(paths) > 12:
            all_results = menu.add_command("Показать все", icon_name="queue")
            all_results.triggered.connect(lambda: self._show_paths(paths))

        button.setMenu(menu)
        button.updateGeometry()

    @staticmethod
    def _open_path(path):
        if path:
            QDesktopServices.openUrl(QUrl.fromLocalFile(path))

    def _show_paths(self, paths):
        dialog = QDialog(self)
        setup_standard_dialog(dialog, title="Результаты", min_width=520, min_height=300)
        layout = QVBoxLayout(dialog)
        view = QListView(dialog)
        view.setTextElideMode(Qt.TextElideMode.ElideNone)
        model = QStringListModel(paths, view)
        view.setModel(model)
        view.setAccessibleName("Пути к результатам")
        view.activated.connect(lambda index: self._open_path(index.data()))
        layout.addWidget(view)
        close = QPushButton("Закрыть", dialog)
        set_dialog_button_shortcut(close, "Esc")
        setup_standard_secondary_button(close, expand=True, icon_name="close")
        close.clicked.connect(dialog.reject)
        layout.addWidget(close)
        dialog.exec()
        dialog.deleteLater()

    def _show_details(self):
        outputs = {
            **{item.path: item.name for item in self.result.new_files},
            **{path: os.path.basename(path) for _, path in self.result.updated_files},
        }
        rows = [
            (issue, status)
            for issues, status in ((self.result.errors, "Ошибка"), (self.result.warnings, "Предупреждение"))
            for issue in issues
        ]
        rows.extend(
            (
                {
                    "path": size.path,
                    "message": f"{format_file_size(size.before)} → {format_file_size(size.after)}",
                },
                "Сжато" if size.after < size.before else "Без изменений",
            )
            for size in self.result.compression_sizes
        )
        represented = {issue.get("path") for issue, _status in rows}
        rows.extend(
            ({"path": path, "name": name, "message": "Результат сохранён"}, "Успешно")
            for path, name in outputs.items()
            if path not in represented
        )
        dialog = QDialog(self)
        setup_standard_dialog(dialog, title="Результат операции", min_width=540, min_height=330)
        dialog.resize(820, 540)
        layout = QVBoxLayout(dialog)
        layout.setContentsMargins(*DIALOG_MARGINS)
        layout.setSpacing(PAGE_SECTION_SPACING)
        colors = standard_palette(resolve_widget_theme_mode(dialog))
        add_dialog_heading(layout, "Результат операции", _TITLES.get(self.result.outcome, "Операция завершена"))

        metrics = QHBoxLayout()
        metrics.setSpacing(PAGE_SECTION_SPACING)
        savings = sum(size.before - size.after for size in self.result.compression_sizes)
        figures = [
            ("Успешно", str(len(outputs)), "success_fg"),
            ("Предупреждения", str(len(self.result.warnings)), "warning_fg"),
            ("Ошибки", str(len(self.result.errors)), "error_fg"),
        ]
        if self.result.compression_sizes:
            figures.append(("Экономия", format_file_size(savings), "accent"))
        for caption, value, color in figures:
            card = QFrame()
            card.setObjectName("result_metric")
            card.setStyleSheet(f"QFrame#result_metric {{ background: {colors['bg']}; border-radius: 6px; }}")
            card_layout = QVBoxLayout(card)
            card_layout.setContentsMargins(*PAGE_CONTENT_MARGINS)
            card_layout.setSpacing(SPACE_SM)
            label = QLabel(caption)
            label.setObjectName("result_caption")
            label.setStyleSheet(f"color: {colors['placeholder']};")
            number = QLabel(value)
            number.setObjectName("result_value")
            number.setStyleSheet(f"color: {colors[color]};")
            card_layout.addWidget(label)
            card_layout.addWidget(number)
            metrics.addWidget(card, 1)
        layout.addLayout(metrics)

        table = QTableWidget(len(rows), 3, dialog)
        table.setStyleSheet(
            "QHeaderView::section, QTableCornerButton::section { border: none; background: palette(button); }"
        )
        table.setAlternatingRowColors(True)
        table.setHorizontalHeaderLabels(("Файл", "Состояние", "Что произошло"))
        table.horizontalHeader().setDefaultAlignment(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter)
        table.setColumnWidth(0, 220)
        table.setColumnWidth(1, 170)
        table.setShowGrid(False)
        table.setSelectionBehavior(QAbstractItemView.SelectionBehavior.SelectRows)
        table.setSelectionMode(QAbstractItemView.SelectionMode.SingleSelection)
        table.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
        table.horizontalHeader().setSectionResizeMode(2, QHeaderView.ResizeMode.Stretch)
        table.verticalHeader().hide()
        table.verticalHeader().setDefaultSectionSize(FILE_LIST_ROW_HEIGHT)
        table.setAccessibleName("Проблемы по файлам")
        for index, (issue, status) in enumerate(rows):
            path = issue.get("path") or ""
            name = issue.get("name") or os.path.basename(path) or "Операция"
            explanation = issue.get("explanation") or (
                "Откройте технические сведения." if status == "Ошибка" else issue["message"]
            )
            for column, text in enumerate((name, status, explanation)):
                item = QTableWidgetItem(text)
                if column == 1:
                    tone = {
                        "Ошибка": "error_fg",
                        "Предупреждение": "warning_fg",
                        "Без изменений": "warning_fg",
                    }.get(status, "success_fg")
                    item.setForeground(QColor(colors[tone]))
                item.setToolTip(path if column == 0 and path else text)
                table.setItem(index, column, item)
        layout.addWidget(table)
        diagnostics = QPlainTextEdit(dialog)
        diagnostics.setObjectName("diagnostic_text")
        diagnostics.setContextMenuPolicy(Qt.ContextMenuPolicy.NoContextMenu)
        diagnostics.setReadOnly(True)
        diagnostics.setAccessibleName("Технические сведения выбранной строки")
        diagnostics.hide()
        layout.addWidget(diagnostics)
        add_dialog_divider(layout)

        actions = QHBoxLayout()
        expand = QPushButton("Технические сведения", dialog)
        expand.setCheckable(True)
        expand.toggled.connect(diagnostics.setVisible)
        copy = QPushButton("Скопировать сведения", dialog)
        copy.clicked.connect(lambda: QApplication.clipboard().setText(diagnostics.toPlainText()))
        retry = QPushButton(f"Повторить для {len(self.retryable)}", dialog)
        retry.setVisible(bool(self.retryable))
        close = QPushButton("Закрыть", dialog)
        close.clicked.connect(dialog.reject)
        for button, icon_name, key in (
            (expand, "details", "D"),
            (copy, "copy", "C"),
            (close, "close", "Esc"),
            (retry, "retry", "R"),
        ):
            set_dialog_button_shortcut(button, key)
            setup_standard_action_button(
                button, variant="primary" if button is retry else "secondary", icon_name=icon_name
            )
            button.setFixedHeight(MAIN_BUTTON_HEIGHT)
            if button is close:
                actions.addStretch()
            actions.addWidget(button)
        layout.addLayout(actions)

        def update_diagnostics():
            row = table.currentRow()
            if row < 0:
                return
            issue, _ = rows[row]
            diagnostics.setPlainText("\n".join(part for part in (issue.get("path"), issue["message"]) if part))

        def retry_files():
            issues = list(self.retryable)
            dialog.accept()
            self.retry_requested.emit(issues)

        retry.clicked.connect(retry_files)
        table.itemSelectionChanged.connect(update_diagnostics)
        if rows:
            table.selectRow(0)
            update_diagnostics()
        dialog.exec()
        dialog.deleteLater()
