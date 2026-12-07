"""Оформление диалогов и запрос текстового значения."""

from PySide6.QtCore import (
    Qt,
)
from PySide6.QtGui import QKeySequence, QShortcut
from PySide6.QtWidgets import (
    QDialog,
    QFrame,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QPushButton,
    QSizePolicy,
    QVBoxLayout,
    QWidget,
)

from app.infrastructure.app_data import _log_ignored_error
from app.ui.theme.control_styles import (
    DIALOG_MARGINS,
    MARGINS_NONE,
    SPACE_SM,
)
from app.ui.widgets.buttons import setup_standard_primary_button, setup_standard_secondary_button
from app.ui.widgets.fields import setup_standard_form_label, setup_standard_line_input
from app.ui.widgets.theme import resolve_widget_theme_mode

_RUSSIAN_KEYS = dict(zip("QWERTYUIOPASDFGHJKLZXCVBNM", "ЙЦУКЕНГШЩЗФЫВАПРОЛДЯЧСМИТЬ", strict=True))


def set_dialog_button_shortcut(button: QPushButton, key: str, *, aliases: tuple[str, ...] = ()) -> None:
    """Показывает сочетание и выполняет действие кнопки в её активном окне."""
    button.setText(f"{button.text()} ({key})")
    keys = []
    for shortcut_key in (key, *aliases):
        keys.append(QKeySequence.fromString(shortcut_key, QKeySequence.SequenceFormat.PortableText))
        if shortcut_key == "Enter":
            keys.append(QKeySequence(Qt.Key.Key_Return))
        elif shortcut_key in _RUSSIAN_KEYS:
            # Qt использует код заглавной буквы и при вводе строчной.
            keys.append(QKeySequence(ord(_RUSSIAN_KEYS[shortcut_key].upper())))

    shortcut = QShortcut(button)
    shortcut.setKeys(keys)
    shortcut.setAutoRepeat(False)

    def activate() -> None:
        if not button.isEnabled():
            return
        if button.menu() is not None:
            button.showMenu()
        else:
            button.click()

    shortcut.activated.connect(activate)


def setup_standard_dialog(
    dialog: QDialog,
    *,
    title: str,
    min_width: int | None = None,
    min_height: int | None = None,
    width: int | None = None,
    height: int | None = None,
    fixed_width: int | None = None,
    size_grip: bool = False,
    allow_minmax: bool = False,
):
    dialog._effective_theme_mode = resolve_widget_theme_mode(dialog.parent())
    parent = dialog.parent()
    if parent is not None:
        try:
            dialog.setStyleSheet(parent.styleSheet())
        except Exception as error:
            _log_ignored_error("setup_standard_dialog", error)
    dialog.setWindowTitle(title)
    dialog.setModal(True)
    dialog.setWindowFlag(Qt.WindowType.WindowContextHelpButtonHint, False)
    if allow_minmax:
        dialog.setWindowFlag(Qt.WindowType.WindowMinMaxButtonsHint, True)
        dialog.setWindowFlag(Qt.WindowType.MSWindowsFixedSizeDialogHint, False)
    if min_width is not None:
        dialog.setMinimumWidth(min_width)
    if min_height is not None:
        dialog.setMinimumHeight(min_height)
    if width is not None and height is not None:
        dialog.resize(width, height)
    elif width is not None:
        dialog.resize(width, dialog.height())
    elif height is not None:
        dialog.resize(dialog.width(), height)
    if fixed_width is not None:
        dialog.setFixedWidth(fixed_width)
    dialog.setSizeGripEnabled(size_grip)
    return dialog


def get_russian_text_input(parent, *, title: str, label: str, text: str = "") -> tuple[str, bool]:
    dialog = QDialog(parent)
    setup_standard_dialog(dialog, title=title, min_width=380)

    layout = QVBoxLayout(dialog)
    layout.setContentsMargins(*DIALOG_MARGINS)
    layout.setSpacing(SPACE_SM)
    add_dialog_heading(layout, title)

    label_widget = QLabel(label)
    setup_standard_form_label(label_widget)
    layout.addWidget(label_widget)

    line_edit = QLineEdit()
    line_edit.setText(text)
    setup_standard_line_input(line_edit)
    layout.addWidget(line_edit)

    buttons_row = QWidget()
    buttons_row.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)
    buttons_layout = QHBoxLayout(buttons_row)
    buttons_layout.setContentsMargins(*MARGINS_NONE)
    buttons_layout.setSpacing(SPACE_SM)
    ok_button = QPushButton("Сохранить", dialog)
    set_dialog_button_shortcut(ok_button, "Enter")
    setup_standard_primary_button(ok_button, expand=True)
    cancel_button = QPushButton("Отмена", dialog)
    set_dialog_button_shortcut(cancel_button, "Esc")
    setup_standard_secondary_button(cancel_button, expand=True)
    buttons_layout.addWidget(ok_button, 1)
    buttons_layout.addWidget(cancel_button, 1)
    layout.addWidget(buttons_row)

    ok_button.clicked.connect(dialog.accept)
    cancel_button.clicked.connect(dialog.reject)

    line_edit.selectAll()
    line_edit.setFocus()

    accepted = dialog.exec() == int(QDialog.DialogCode.Accepted)
    return line_edit.text(), accepted


def add_dialog_heading(layout: QVBoxLayout, title: str, description: str = "") -> None:
    heading = QLabel(title)
    heading.setObjectName("dialog_heading")
    heading.setTextFormat(Qt.TextFormat.PlainText)
    heading.setWordWrap(True)
    layout.addWidget(heading)
    if description:
        hint = QLabel(description)
        hint.setObjectName("dialog_description")
        hint.setTextFormat(Qt.TextFormat.PlainText)
        hint.setWordWrap(True)
        layout.addWidget(hint)


def add_dialog_divider(layout: QVBoxLayout) -> None:
    divider = QFrame()
    divider.setObjectName("dialog_divider")
    divider.setFixedHeight(1)
    layout.addWidget(divider)
