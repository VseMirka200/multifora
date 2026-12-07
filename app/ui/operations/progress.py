"""Диалог прогресса файловой операции."""

from PySide6.QtCore import Qt, QTimer, Signal
from PySide6.QtWidgets import (
    QDialog,
    QFrame,
    QHBoxLayout,
    QLabel,
    QPlainTextEdit,
    QProgressBar,
    QPushButton,
    QScrollArea,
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
    """Показывает статус, прогресс и запрос на отмену операции."""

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

        self.status_label = QLabel(_DEFAULT_STATUS)
        self.status_label.setWordWrap(True)
        self.status_label.setTextFormat(Qt.TextFormat.PlainText)
        self.status_scroll = QScrollArea(self)
        self.status_scroll.setObjectName("progressStatusScroll")
        self.status_scroll.setFrameShape(QFrame.Shape.NoFrame)
        self.status_scroll.setWidgetResizable(True)
        self.status_scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        self.status_scroll.setWidget(self.status_label)
        layout.addWidget(self.status_scroll)

        self.terminal = QPlainTextEdit(self)
        self.terminal.setObjectName("conversion_terminal")
        self.terminal.setAccessibleName("Журнал конвертации")
        self.terminal.setReadOnly(True)
        self.terminal.setMaximumBlockCount(120)
        self.terminal.hide()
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
        self.status_label.setStyleSheet(f"color: {colors['placeholder']};")
        background, foreground = ("#edf6e9", "#234627") if mode == "light" else ("#101a14", "#b3ec99")
        self.terminal.setStyleSheet(
            "QPlainTextEdit#conversion_terminal {"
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
            if self.terminal.isHidden():
                self.set_status("Отмена операции")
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
        if not self.terminal.isHidden():
            line = " ".join(text.splitlines()).strip()
            if line:
                self.terminal.appendPlainText(f"> {line}")
            return
        self.status_label.setText(text)
        left, _top, right, _bottom = DIALOG_MARGINS
        available_width = max(1, self.width() - left - right)
        required_height = max(
            self.status_label.fontMetrics().height(), self.status_label.heightForWidth(available_width)
        )
        self.status_label.setMinimumHeight(required_height)
        screen = self.screen()
        max_height = max(80, screen.availableGeometry().height() // 3) if screen else 240
        self.status_scroll.setFixedHeight(min(required_height + 2, max_height))
        self.layout().activate()
        self.adjustSize()

    def start_conversion_terminal(self) -> None:
        self._completion_timer.stop()
        self.terminal.clear()
        self.status_scroll.hide()
        self.terminal.show()
        self.set_status("Запуск модуля конвертации")

    def finish_conversion_terminal(self, summary: str) -> None:
        self.set_status(summary)
        self.cancel_button.setText("Закрыть")
        self.cancel_button.setEnabled(True)
        self._completion_timer.start()

    def show_progress(self, status_text: str = _DEFAULT_STATUS, *, indeterminate: bool = False) -> None:
        if self._completion_timer.isActive():
            self.reset()
        self.setFixedWidth(self._width_for_screen())
        if self.terminal.isHidden():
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
        self.progress_bar.setValue(0)
        self.cancel_button.setVisible(False)
        self.cancel_button.setEnabled(True)
        self.hide()
        self.terminal.hide()
        self.terminal.clear()
        self.status_scroll.show()
