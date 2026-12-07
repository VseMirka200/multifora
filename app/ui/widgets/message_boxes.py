from __future__ import annotations

from collections.abc import Iterable

from PySide6.QtCore import QEvent, Qt
from PySide6.QtGui import QFontMetrics
from PySide6.QtWidgets import (
    QBoxLayout,
    QCheckBox,
    QDialog,
    QFrame,
    QHBoxLayout,
    QLabel,
    QMessageBox,
    QPushButton,
    QScrollArea,
    QSizePolicy,
    QVBoxLayout,
)

from app.infrastructure.app_data import _log_ignored_error
from app.ui.theme.control_styles import DIALOG_MARGINS, PAGE_SECTION_SPACING
from app.ui.theme.icons import ui_icon
from app.ui.widgets.buttons import setup_standard_action_button
from app.ui.widgets.dialogs import (
    add_dialog_divider,
    add_dialog_heading,
    set_dialog_button_shortcut,
    setup_standard_dialog,
)
from app.ui.widgets.theme import resolve_widget_theme_mode

_MESSAGE_BOX_HOOKS_INSTALLED = False
_DIALOG_MIN_WIDTH = 360
_DIALOG_MAX_WIDTH = 680
_ICON_SIZE = 28
_BUTTON_MIN_WIDTH = 84
_BUTTON_HORIZONTAL_PADDING = 20
_CHOICE_KEYS = {"yes": "Y", "no": "N", "ok": "Enter", "retry": "R"}
_CONFIRMATION_LETTERS = {"yes": "yн", "no": "nт"}


class _MessageChoiceDialog(QDialog):
    def __init__(self, parent) -> None:
        super().__init__(parent)
        self.letter_buttons: dict[str, QPushButton] = {}

    def event(self, event: QEvent) -> bool:
        event_type = event.type()
        if event_type in (QEvent.Type.ShortcutOverride, QEvent.Type.KeyPress):
            modifiers = event.modifiers() & ~Qt.KeyboardModifier.ShiftModifier
            if modifiers == Qt.KeyboardModifier.NoModifier:
                # Qt может передать букву в тексте события без кода для QShortcut.
                button = self.letter_buttons.get(event.text().casefold())
                if button is not None and button.isEnabled():
                    event.accept()
                    if event_type == QEvent.Type.KeyPress and not event.isAutoRepeat():
                        button.click()
                    return True
        return super().event(event)


def _setup_message_box_button(
    button: QPushButton,
    *,
    variant: str = "secondary",
) -> QPushButton:
    setup_standard_action_button(button, variant=variant, expand=True)
    try:
        button.ensurePolished()
        button.updateGeometry()
    except Exception as error:
        _log_ignored_error("_setup_message_box_button", error)
    text_width = QFontMetrics(button.font()).horizontalAdvance(button.text())
    button.setMinimumWidth(
        max(
            _BUTTON_MIN_WIDTH,
            button.sizeHint().width(),
            text_width + _BUTTON_HORIZONTAL_PADDING,
        )
    )
    return button


def _resolve_message_box_icon(widget, icon: QMessageBox.Icon):
    icon_map = {
        QMessageBox.Icon.Information: "details",
        QMessageBox.Icon.Warning: "warning",
        QMessageBox.Icon.Critical: "warning",
        QMessageBox.Icon.Question: "help",
    }
    name = icon_map.get(icon)
    return ui_icon(name, resolve_widget_theme_mode(widget)) if name else None


def show_app_choice(
    parent,
    title: str,
    text: str,
    choices: Iterable[tuple[str, str, str]],
    *,
    icon: QMessageBox.Icon = QMessageBox.Icon.Question,
    default_key: str | None = None,
    cancel_key: str | None = None,
    extra_widget=None,
    confirmation_shortcuts: bool = True,
) -> str | None:
    """Показывает единый диалог приложения и возвращает ключ выбранной кнопки."""
    choices = tuple(choices)
    dialog = _MessageChoiceDialog(parent)
    dialog.setObjectName("appMessageDialog")
    setup_standard_dialog(dialog, title=str(title))

    layout = QVBoxLayout(dialog)
    layout.setContentsMargins(*DIALOG_MARGINS)
    layout.setSpacing(PAGE_SECTION_SPACING)
    add_dialog_heading(layout, str(title))

    content_row = QHBoxLayout()
    content_row.setObjectName("appMessageContentRow")
    content_row.setContentsMargins(0, 0, 0, 0)
    content_row.setSpacing(10)

    icon_label = QLabel()
    icon_label.setObjectName("appMessageIcon")
    icon_label.setAlignment(Qt.AlignmentFlag.AlignHCenter | Qt.AlignmentFlag.AlignVCenter)
    icon_label.setFixedWidth(_ICON_SIZE)
    icon_label.setMinimumHeight(_ICON_SIZE)
    icon_label.setSizePolicy(QSizePolicy.Policy.Fixed, QSizePolicy.Policy.Expanding)
    resolved_icon = _resolve_message_box_icon(dialog, icon)
    if resolved_icon is not None:
        icon_label.setPixmap(resolved_icon.pixmap(_ICON_SIZE, _ICON_SIZE))
    content_row.addWidget(icon_label)

    text_label = QLabel(str(text))
    text_label.setObjectName("appMessageText")
    text_label.setWordWrap(True)
    text_label.setTextFormat(Qt.TextFormat.PlainText)
    text_label.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
    text_label.setAlignment(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter)
    text_label.setMinimumHeight(36)
    screen = dialog.screen()
    available = screen.availableGeometry() if screen is not None else None
    if (
        len(str(text)) > 500
        or str(text).count("\n") >= 8
        or (available is not None and available.height() < 480 and len(str(text)) > 100)
    ):
        text_scroll = QScrollArea(dialog)
        text_scroll.setObjectName("appMessageTextScroll")
        text_scroll.setFrameShape(QFrame.Shape.NoFrame)
        text_scroll.setWidgetResizable(True)
        text_scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        text_scroll.setWidget(text_label)
        text_scroll.setMinimumHeight(120)
        text_scroll.setMaximumHeight(min(360, max(120, available.height() // 2)) if available else 360)
        content_row.addWidget(text_scroll, 1)
    else:
        content_row.addWidget(text_label, 1, Qt.AlignmentFlag.AlignVCenter)
    layout.addLayout(content_row)

    if extra_widget is not None:
        extra_row = QHBoxLayout()
        extra_row.setObjectName("appMessageExtraRow")
        extra_row.setContentsMargins(0, 0, 0, 0)
        extra_row.setSpacing(0)
        extra_row.addSpacing(_ICON_SIZE + content_row.spacing())
        extra_row.addWidget(extra_widget, 1)
        layout.addLayout(extra_row)

    add_dialog_divider(layout)
    button_row = QHBoxLayout()
    button_row.setContentsMargins(0, 0, 0, 0)
    button_row.setSpacing(8)
    selected = {"key": None}
    buttons: list[QPushButton] = []
    choice_keys = {key for key, _label, _variant in choices}
    is_confirmation = {"yes", "no"}.issubset(choice_keys)
    # Enter и Esc едины для всех подтверждений; для опасных действий
    # не добавляем Delete как дополнительную клавишу отмены.
    confirmation_bindings = (
        {
            "yes": ("Enter", ("Y",)),
            "no": ("Esc", ("N", "Del") if confirmation_shortcuts else ("N",)),
        }
        if is_confirmation
        else {}
    )

    def select(key: str) -> None:
        selected["key"] = key
        dialog.accept()

    for position, (key, label, variant) in enumerate(choices, start=1):
        button = QPushButton(label, dialog)
        button.setObjectName(f"appMessageButton_{key}")
        fallback_key = _CHOICE_KEYS.get(key, "Esc" if key == cancel_key else str(position))
        shortcut_key, aliases = confirmation_bindings.get(key, (fallback_key, ()))
        set_dialog_button_shortcut(button, shortcut_key, aliases=aliases)
        button = _setup_message_box_button(button, variant=variant)
        button.clicked.connect(lambda _checked=False, choice_key=key: select(choice_key))
        if is_confirmation:
            for letter in _CONFIRMATION_LETTERS.get(key, ""):
                dialog.letter_buttons[letter] = button
        if key == default_key:
            button.setDefault(True)
            button.setFocus()
        button_row.addWidget(button, 1)
        buttons.append(button)

    layout.addLayout(button_row)

    metrics = QFontMetrics(text_label.font())
    longest_line = max(
        (metrics.horizontalAdvance(line) for line in str(text).splitlines()),
        default=0,
    )
    content_width = max(_DIALOG_MIN_WIDTH, min(_DIALOG_MAX_WIDTH, longest_line + 90))
    horizontal_margins = DIALOG_MARGINS[0] + DIALOG_MARGINS[2]
    buttons_width = sum(button.minimumWidth() for button in buttons) + max(0, len(buttons) - 1) * 8 + horizontal_margins
    if available is not None and buttons_width > available.width() - 32:
        button_row.setDirection(QBoxLayout.Direction.TopToBottom)
        buttons_width = max((button.minimumWidth() for button in buttons), default=0) + horizontal_margins
    dialog_width = max(content_width, buttons_width)
    if available is not None:
        dialog_width = min(dialog_width, max(240, available.width() - 32))
    text_label.setMaximumWidth(max(120, dialog_width - 76))
    dialog.setMinimumWidth(dialog_width)
    dialog.setMaximumWidth(dialog_width)
    dialog.resize(dialog_width, dialog.sizeHint().height())

    dialog.exec()
    return selected["key"] if selected["key"] is not None else cancel_key


def show_app_confirmation(
    parent,
    title: str,
    text: str,
    *,
    icon: QMessageBox.Icon = QMessageBox.Icon.Question,
    default_no: bool = True,
    yes_text: str = "Да",
    no_text: str = "Нет",
    destructive: bool = False,
) -> bool:
    result = show_app_choice(
        parent,
        title,
        text,
        (
            ("yes", yes_text, "primary"),
            ("no", no_text, "secondary"),
        ),
        icon=icon,
        default_key="no" if default_no else "yes",
        cancel_key="no",
        confirmation_shortcuts=not destructive,
    )
    return result == "yes"


def show_app_confirmation_with_checkbox(
    parent,
    title: str,
    text: str,
    checkbox_text: str,
    *,
    icon: QMessageBox.Icon = QMessageBox.Icon.Warning,
    default_no: bool = True,
    checkbox_checked: bool = False,
    yes_text: str = "Удалить",
    no_text: str = "Отмена",
    destructive: bool = True,
) -> tuple[bool, bool]:
    """Показывает подтверждение с дополнительным безопасно выключенным флажком."""
    checkbox = QCheckBox(str(checkbox_text), parent)
    checkbox.setObjectName("appMessageCheckbox")
    checkbox.setChecked(bool(checkbox_checked))
    checked_state = {"value": checkbox.isChecked()}
    checkbox.toggled.connect(lambda checked: checked_state.update(value=bool(checked)))
    result = show_app_choice(
        parent,
        title,
        text,
        (
            ("yes", yes_text, "primary"),
            ("no", no_text, "secondary"),
        ),
        icon=icon,
        default_key="no" if default_no else "yes",
        cancel_key="no",
        extra_widget=checkbox,
        confirmation_shortcuts=not destructive,
    )
    return result == "yes", checked_state["value"]


def _show_localized_message_box(parent, title, text, icon, default_button=QMessageBox.StandardButton.Ok):
    """Показывает локализованное модальное сообщение приложения."""
    show_app_choice(
        parent,
        str(title),
        str(text),
        (("ok", "Хорошо", "secondary"),),
        icon=icon,
        default_key="ok",
        cancel_key="ok",
    )
    return QMessageBox.StandardButton.Ok


def install_warning_suppression_hook():
    global _MESSAGE_BOX_HOOKS_INSTALLED
    if _MESSAGE_BOX_HOOKS_INSTALLED:
        return

    def _warning_owner(parent):
        current = parent
        visited = set()
        while current is not None and id(current) not in visited:
            visited.add(id(current))
            if hasattr(current, "disable_warning_dialogs"):
                return current
            parent_getter = getattr(current, "parentWidget", None)
            current = parent_getter() if callable(parent_getter) else None
        return parent

    def _warning(parent, title, text, *args, **kwargs):
        owner = _warning_owner(parent)
        if owner is not None and bool(getattr(owner, "disable_warning_dialogs", False)):
            status_bar = getattr(owner, "status_bar", None)
            show_warning = getattr(status_bar, "show_warning", None)
            if not callable(show_warning):
                show_warning = getattr(status_bar, "showMessage", None)
            if callable(show_warning):
                try:
                    show_warning(str(text))
                except Exception as error:
                    _log_ignored_error("_warning", error)
            if callable(getattr(owner, "log_event", None)):
                try:
                    owner.log_event(f"{title}: {text}", "WARN")
                except Exception as error:
                    _log_ignored_error("_warning", error)
            return QMessageBox.StandardButton.Ok
        return _show_localized_message_box(parent, title, text, QMessageBox.Icon.Warning)

    def _information(parent, title, text, *args, **kwargs):
        return _show_localized_message_box(parent, title, text, QMessageBox.Icon.Information)

    def _critical(parent, title, text, *args, **kwargs):
        return _show_localized_message_box(parent, title, text, QMessageBox.Icon.Critical)

    def _question(parent, title, text, *args, **kwargs):
        default_button = kwargs.get("defaultButton", QMessageBox.StandardButton.No)
        if len(args) >= 2:
            default_button = args[1]
        accepted = show_app_confirmation(
            parent,
            str(title),
            str(text),
            default_no=default_button != QMessageBox.StandardButton.Yes,
        )
        return QMessageBox.StandardButton.Yes if accepted else QMessageBox.StandardButton.No

    QMessageBox.warning = staticmethod(_warning)
    QMessageBox.information = staticmethod(_information)
    QMessageBox.critical = staticmethod(_critical)
    QMessageBox.question = staticmethod(_question)
    _MESSAGE_BOX_HOOKS_INSTALLED = True
