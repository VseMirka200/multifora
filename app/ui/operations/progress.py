"""Диалог прогресса файловой операции."""

from PySide6.QtCore import Qt, QTimer, Signal
from PySide6.QtWidgets import (
    QDialog,
    QHBoxLayout,
    QLabel,
    QPlainTextEdit,
    QProgressBar,
    QPushButton,
    QVBoxLayout,
)

from app.ui.theme.control_styles import DIALOG_MARGINS, PAGE_SECTION_SPACING
from app.ui.theme.palette import standard_palette
from app.ui.theme.typography import CAPTION_PX, MONOSPACE_FAMILY
from app.ui.widgets.buttons import setup_standard_secondary_button
from app.ui.widgets.dialogs import (
    add_dialog_divider,
    add_dialog_heading,
    set_dialog_button_shortcut,
    setup_standard_dialog,
)

_DEFAULT_STATUS = "Выполняется операция"


class OperationProgressDialog(QDialog):
    """Показывает журнал, прогресс и запрос на отмену операции."""

    cancel_requested = Signal()

    def __init__(self, parent, theme_mode: str):
        super().__init__(parent)
        self._effective_theme_mode = theme_mode
        self.setObjectName("progress_dialog")
        setup_standard_dialog(self, title="Выполнение операции", fixed_width=self._width_for_screen())
        self.setModal(False)
        self.setWindowModality(Qt.WindowModality.NonModal)
        self.setWindowFlag(Qt.WindowType.WindowCloseButtonHint, False)

        layout = QVBoxLayout(self)
        layout.setContentsMargins(*DIALOG_MARGINS)
        layout.setSpacing(PAGE_SECTION_SPACING)
        add_dialog_heading(layout, "Выполнение операции")

        self.terminal = QPlainTextEdit(self)
        self.terminal.setObjectName("operation_terminal")
        self.terminal.setAccessibleName("Журнал операции")
        self.terminal.setReadOnly(True)
        self.terminal.setMaximumBlockCount(120)
        layout.addWidget(self.terminal)
        self._completion_timer = QTimer(self, singleShot=True, interval=1800)
        self._completion_timer.timeout.connect(self.reset)

        self.progress_bar = QProgressBar()
        self.progress_bar.setObjectName("operation_progress_track")
        self.progress_bar.setTextVisible(False)
        self.progress_bar.setFixedHeight(8)
        self.progress_bar.setValue(0)
        layout.addWidget(self.progress_bar)
        self.percentage = QLabel("0%")
        self.percentage.setObjectName("progress_percentage")
        self.progress_bar.valueChanged.connect(lambda value: self.percentage.setText(f"{max(0, value)}%"))
        layout.addWidget(self.percentage)

        add_dialog_divider(layout)
        footer = QHBoxLayout()
        footer.addStretch()
        self.cancel_button = QPushButton("Отмена", self)
        set_dialog_button_shortcut(self.cancel_button, "Esc")
        setup_standard_secondary_button(self.cancel_button, expand=True)
        self.cancel_button.setMinimumWidth(116)
        self.cancel_button.clicked.connect(self._request_cancel)
        footer.addWidget(self.cancel_button)
        layout.addLayout(footer)
        self.apply_theme(theme_mode)

    def apply_theme(self, mode: str) -> None:
        self._effective_theme_mode = mode
        colors = standard_palette(mode)
        background, foreground = ("#edf6e9", "#234627") if mode == "light" else ("#101a14", "#b3ec99")
        self.terminal.setStyleSheet(
            "QPlainTextEdit#operation_terminal {"
            f'font-family: "{MONOSPACE_FAMILY}"; font-size: {CAPTION_PX}px; '
            f"background-color: {background}; color: {foreground}; "
            f"border: 1px solid {colors['border']}; border-radius: 6px; padding: 6px; "
            f"selection-background-color: {colors['inactive_accent']}; selection-color: {colors['fg']};"
            "}"
        )
        self.terminal.ensurePolished()
        self.terminal.setFixedHeight(self.terminal.fontMetrics().lineSpacing() * 6 + 22)
        self.percentage.setStyleSheet(f"color: {colors['accent']};")
        self.progress_bar.setStyleSheet(
            f"QProgressBar#operation_progress_track {{ background: {colors['raised']}; border: none; "
            "border-radius: 4px; min-height: 8px; max-height: 8px; } "
            f"QProgressBar#operation_progress_track::chunk {{ background: {colors['accent']}; border-radius: 4px; }}"
        )

    def _request_cancel(self) -> None:
        if self._completion_timer.isActive():
            self.reset()
            return
        if self.cancel_button.isEnabled():
            self.cancel_button.setEnabled(False)
            self.cancel_requested.emit()

    def reject(self) -> None:
        self._request_cancel()

    def closeEvent(self, event) -> None:
        self._request_cancel()
        event.ignore()

    def _width_for_screen(self) -> int:
        screen = self.parentWidget().screen() if self.parentWidget() else self.screen()
        return min(500, max(240, screen.availableGeometry().width() - 32)) if screen else 500

    def set_status(self, text: str) -> None:
        line = " ".join(text.splitlines()).strip()
        if line:
            self.terminal.appendPlainText(f"> {line}")

    def show_completion(self, summary: str) -> None:
        self.set_status(summary)
        self.cancel_button.setText("Закрыть")
        self.cancel_button.setEnabled(True)
        self._completion_timer.start()

    def show_progress(self, status_text: str = _DEFAULT_STATUS, *, indeterminate: bool = False) -> None:
        if self._completion_timer.isActive():
            self.reset()
        self.setFixedWidth(self._width_for_screen())
        self.set_status(status_text)
        self.progress_bar.setVisible(True)
        self.progress_bar.setRange(0, 0 if indeterminate else 100)
        self.percentage.setVisible(not indeterminate)
        self.cancel_button.setText("Отмена")
        self.cancel_button.setVisible(True)
        self.cancel_button.setEnabled(True)
        self.show()
        self.raise_()
        self.activateWindow()
        self.adjustSize()

    def reset(self) -> None:
        self._completion_timer.stop()
        self.progress_bar.setVisible(True)
        self.progress_bar.setRange(0, 100)
        self.progress_bar.setValue(0)
        self.cancel_button.setVisible(False)
        self.cancel_button.setEnabled(True)
        self.hide()
        self.terminal.clear()
