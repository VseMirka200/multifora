"""Выбор и восстановление папки результата для панели операции."""

import os
from pathlib import Path

from PySide6.QtCore import Signal
from PySide6.QtWidgets import QFileDialog, QHBoxLayout, QLineEdit, QVBoxLayout, QWidget

from app.ui.operations.layout import create_operation_label
from app.ui.qt_utils import signals_blocked
from app.ui.theme.control_styles import MARGINS_NONE, SPACE_SM
from app.ui.widgets.buttons import IconButton, setup_standard_secondary_button
from app.ui.widgets.fields import ChoiceButtons, setup_standard_line_input


class OutputFolderField(QWidget):
    changed = Signal()

    def __init__(self, mode_selector: ChoiceButtons, *, expand_button: bool = False):
        super().__init__()
        self.mode_selector = mode_selector
        layout = QVBoxLayout(self)
        layout.setContentsMargins(*MARGINS_NONE)
        layout.setSpacing(SPACE_SM)
        layout.addWidget(create_operation_label("Папка сохранения:"))

        row = QHBoxLayout()
        row.setSpacing(SPACE_SM)
        self.path_input = QLineEdit()
        self.path_input.setReadOnly(True)
        self.path_input.setPlaceholderText("Выберите папку сохранения")
        setup_standard_line_input(self.path_input)
        row.addWidget(self.path_input, 1)

        self.browse_button = IconButton("Выбрать папку")
        setup_standard_secondary_button(self.browse_button, expand=expand_button)
        row.addWidget(self.browse_button, int(expand_button))
        layout.addLayout(row)
        mode_selector.currentIndexChanged.connect(self._on_mode_changed)
        self.path_input.textChanged.connect(self.changed)
        self._sync_visibility()

    @property
    def mode(self) -> str:
        return str(self.mode_selector.currentData())

    @property
    def path(self) -> str:
        return self.path_input.text().strip()

    def restore(self, mode: str, path: str) -> None:
        with signals_blocked(self.mode_selector), signals_blocked(self.path_input):
            index = self.mode_selector.findData(mode)
            if index >= 0:
                self.mode_selector.setCurrentIndex(index)
            self.path_input.setText(path)
        self._sync_visibility()
        self.changed.emit()

    def choose(self, parent: QWidget, title: str, source_path: str = "") -> str:
        initial = self.path
        if not os.path.isdir(initial):
            initial = str(Path(source_path).parent) if source_path else ""
        folder = QFileDialog.getExistingDirectory(parent, title, initial, options=QFileDialog.Option.ShowDirsOnly)
        if not folder:
            return ""
        normalized = os.path.normpath(folder)
        self.path_input.setText(normalized)
        return normalized

    def _on_mode_changed(self) -> None:
        self._sync_visibility()
        self.changed.emit()

    def _sync_visibility(self) -> None:
        visible = self.mode == "custom"
        self.setVisible(visible)
        self.path_input.setEnabled(visible)
        self.browse_button.setEnabled(visible)
