"""Общее меню сохранения и поле папки для конвертации и сжатия."""

import os
from pathlib import Path

from PySide6.QtCore import QEasingCurve, QVariantAnimation, Signal
from PySide6.QtWidgets import QFileDialog, QHBoxLayout, QLineEdit, QSizePolicy, QVBoxLayout, QWidget

from app.ui.operations.layout import create_operation_label
from app.ui.qt_utils import signals_blocked
from app.ui.theme.control_styles import SPACE_SM
from app.ui.widgets.buttons import IconButton, setup_standard_secondary_button
from app.ui.widgets.fields import MenuLikeComboBox, setup_standard_dropdown, setup_standard_line_input

OUTPUT_MODE_LABEL = "Способ сохранения"
OUTPUT_MODE_LABELS = {
    "ask": "Спрашивать",
    "replace": "Заменить исходные",
    "alongside": "Рядом с исходными",
    "source_subfolder": "В подпапку «Конвертированные»",
    "custom": "В другую папку",
}


class OutputFolderField(QWidget):
    """Хранит способ сохранения и показывает путь, когда нужна отдельная папка."""

    changed = Signal()
    height_changed = Signal()

    def __init__(self, modes: tuple[str, ...], *, default_mode: str, top_spacing: int = 0):
        super().__init__()
        self.mode_selector = MenuLikeComboBox()
        for mode in modes:
            self.mode_selector.addItem(OUTPUT_MODE_LABELS[mode], mode)
        self.mode_selector.setCurrentIndex(self.mode_selector.findData(default_mode))
        setup_standard_dropdown(self.mode_selector)
        self._active = True
        self.setSizePolicy(QSizePolicy.Policy.Preferred, QSizePolicy.Policy.Fixed)
        self._reveal_height: int | None = None
        self._content = QWidget(self)
        layout = QVBoxLayout(self._content)
        layout.setContentsMargins(0, top_spacing, 0, 0)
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
        setup_standard_secondary_button(self.browse_button, expand=False)
        row.addWidget(self.browse_button)
        layout.addLayout(row)

        self._reveal_animation = QVariantAnimation(self, duration=220)
        self._reveal_animation.setEasingCurve(QEasingCurve.Type.InOutCubic)
        self._reveal_animation.valueChanged.connect(self._set_reveal_height)
        self._reveal_animation.finished.connect(self._finish_reveal)
        self.mode_selector.currentIndexChanged.connect(self._on_mode_changed)
        self.path_input.textChanged.connect(self.changed)
        self._sync_visibility()

    @property
    def mode(self) -> str:
        return str(self.mode_selector.currentData())

    @property
    def path(self) -> str:
        return self.path_input.text().strip()

    def set_active(self, active: bool) -> None:
        """Скрывает поле неактивного режима, сохраняя введённый путь в виджете."""
        if self._active != active:
            self._active = active
            self._sync_visibility()

    def restore(self, mode: str, path: str) -> None:
        """Загружает режим и путь из настроек, затем сообщает об изменении один раз."""
        with signals_blocked(self.mode_selector), signals_blocked(self.path_input):
            index = self.mode_selector.findData(mode)
            if index >= 0:
                self.mode_selector.setCurrentIndex(index)
            self.path_input.setText(path)
        self._sync_visibility()
        self.changed.emit()

    def choose(self, parent: QWidget, title: str, source_path: str = "") -> str:
        """Открывает выбор папки и обновляет поле. При отмене возвращает пустую строку."""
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
        self._sync_visibility(animate=self.mode_selector.isVisible())
        self.changed.emit()

    def sizeHint(self):
        hint = self._content.sizeHint()
        if self._reveal_height is not None:
            hint.setHeight(self._reveal_height)
        return hint

    def minimumSizeHint(self):
        hint = self._content.minimumSizeHint()
        if self._reveal_height is not None:
            hint.setHeight(self._reveal_height)
        return hint

    def resizeEvent(self, event) -> None:
        super().resizeEvent(event)
        # Содержимое выезжает из-за верхнего края, сохраняя высоту полей.
        content_height = self._content.sizeHint().height()
        self._content.setGeometry(0, self.height() - content_height, self.width(), content_height)

    def _set_reveal_height(self, height: int) -> None:
        if self._reveal_height != height:
            self._reveal_height = height
            self.updateGeometry()
            self.height_changed.emit()

    def _finish_reveal(self) -> None:
        self.setVisible(self._active and self.mode == "custom")
        self._reveal_height = None
        self.updateGeometry()
        self.height_changed.emit()

    def _sync_visibility(self, *, animate: bool = False) -> None:
        visible = self._active and self.mode == "custom"
        self.path_input.setEnabled(visible)
        self.browse_button.setEnabled(visible)
        self._reveal_animation.stop()
        if not animate:
            self._finish_reveal()
            return

        full_height = self._content.sizeHint().height()
        start = self._reveal_height
        if start is None:
            start = 0 if self.isHidden() else full_height
        end = full_height if visible else 0
        if start == end:
            self._finish_reveal()
            return

        # При смене выбора во время анимации продолжаем с текущей высоты.
        self._reveal_height = start
        self.show()
        with signals_blocked(self._reveal_animation):
            self._reveal_animation.setStartValue(start)
            self._reveal_animation.setEndValue(end)
        self._reveal_animation.start()
