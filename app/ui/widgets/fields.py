"""Поля ввода, выпадающий выбор и подписи к полям."""

from PySide6.QtCore import (
    QEasingCurve,
    QLineF,
    QRectF,
    QSize,
    Qt,
    QVariantAnimation,
    Signal,
)
from PySide6.QtGui import (
    QActionGroup,
    QColor,
    QIcon,
    QPainter,
)
from PySide6.QtWidgets import (
    QAbstractItemView,
    QAbstractSpinBox,
    QButtonGroup,
    QComboBox,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QListView,
    QPlainTextEdit,
    QPushButton,
    QSizePolicy,
    QStyle,
    QStyledItemDelegate,
    QStyleOptionButton,
    QStyleOptionToolButton,
    QStylePainter,
    QTextEdit,
    QToolButton,
    QWidget,
)

from app.infrastructure.app_data import _log_ignored_error
from app.ui.theme.control_styles import FIELD_HEIGHT, MARGINS_NONE, STANDARD_FORM_LABEL_STYLE
from app.ui.theme.field_styles import build_standard_field_style
from app.ui.theme.palette import standard_palette
from app.ui.theme.typography import fit_caption
from app.ui.widgets.buttons import draw_dropdown_arrow
from app.ui.widgets.menus import StandardPopupMenu, setup_standard_popup_menu, sync_standard_menu_width
from app.ui.widgets.theme import _refresh_widget_style, resolve_widget_theme_mode


def apply_standard_field_style(widget):
    theme = resolve_widget_theme_mode(widget)
    # В приложении не используется стандартное контекстное меню редактирования
    # Qt (Undo/Redo/Cut/Copy/Paste). Контекстные меню приложения остаются
    # доступны на списках и таблицах.
    if isinstance(widget, (QLineEdit, QTextEdit, QPlainTextEdit, QAbstractSpinBox)):
        widget.setContextMenuPolicy(Qt.ContextMenuPolicy.NoContextMenu)
    name = widget.objectName() if hasattr(widget, "objectName") else ""
    if isinstance(widget, MenuLikeComboBox):
        widget.setStyleSheet(build_standard_field_style(theme, "menu"))
        return widget
    if isinstance(widget, QComboBox):
        widget.setStyleSheet(build_standard_field_style(theme, "combo"))
        return widget
    if isinstance(widget, QAbstractSpinBox):
        widget.setStyleSheet(build_standard_field_style(theme, "spin"))
        return widget
    if isinstance(widget, QTextEdit):
        widget.setStyleSheet(build_standard_field_style(theme, "textedit"))
        return widget
    if isinstance(widget, QLineEdit):
        if isinstance(widget.parentWidget(), QAbstractSpinBox):
            return widget
        if name == "header_cell_br":
            widget.setStyleSheet(build_standard_field_style(theme, "header"))
            return widget
        widget.setStyleSheet(build_standard_field_style(theme, "line"))
        return widget
    if isinstance(widget, QToolButton) and name in {
        "header_cell_tl",
        "header_cell_tr",
    }:
        widget.setStyleSheet(build_standard_field_style(theme, "header"))
        return widget
    if isinstance(widget, QAbstractItemView) and name == "files_list":
        widget.setStyleSheet(build_standard_field_style(theme, "surface"))
        return widget
    return widget


def refresh_standard_field_styles(root: QWidget):
    if root is None:
        return root
    try:
        for widget in root.findChildren(QLineEdit):
            apply_standard_field_style(widget)
        for widget in root.findChildren(QTextEdit):
            apply_standard_field_style(widget)
        for widget in root.findChildren(QPlainTextEdit):
            apply_standard_field_style(widget)
        for widget in root.findChildren(QAbstractSpinBox):
            apply_standard_field_style(widget)
        for widget in root.findChildren(QComboBox):
            apply_standard_field_style(widget)
        for widget in root.findChildren(QToolButton):
            if widget.objectName() in {
                "header_cell_tl",
                "header_cell_tr",
                "menu_like_combo",
            }:
                apply_standard_field_style(widget)
        for widget in root.findChildren(QAbstractItemView):
            if widget.objectName() == "files_list":
                apply_standard_field_style(widget)
    except Exception as error:
        _log_ignored_error("refresh_standard_field_styles", error)
    return root


class ComboPopupItemDelegate(QStyledItemDelegate):
    def __init__(self, combo: QComboBox):
        super().__init__(combo)
        self._combo = combo

    def sizeHint(self, option, index):
        hint = super().sizeHint(option, index)
        hint.setHeight(max(22, self._combo.height()))
        return hint


def setup_standard_dropdown(widget, *, fixed_width: int | None = None):
    widget.setFixedHeight(FIELD_HEIGHT)
    widget.setMinimumWidth(0)
    if fixed_width is not None:
        widget.setFixedWidth(fixed_width)
        widget.setSizePolicy(QSizePolicy.Policy.Fixed, QSizePolicy.Policy.Fixed)
    else:
        widget.setMaximumWidth(16777215)
        widget.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)

    if isinstance(widget, MenuLikeComboBox):
        apply_standard_field_style(widget)
        return widget

    if not isinstance(widget, QComboBox):
        return widget

    try:
        widget.setEditable(True)
        line_edit = widget.lineEdit()
        if line_edit is not None:
            line_edit.setReadOnly(True)
            line_edit.setAlignment(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter)
            line_edit.setFont(widget.font())
    except Exception as error:
        _log_ignored_error("setup_standard_dropdown", error)

    try:
        view = QListView(widget)
        view.setTextElideMode(Qt.TextElideMode.ElideNone)
        view.setSpacing(0)
        view.setUniformItemSizes(True)
        view.setItemDelegate(ComboPopupItemDelegate(widget))
        widget.setView(view)
    except Exception as error:
        _log_ignored_error("setup_standard_dropdown", error)

    apply_standard_field_style(widget)

    return widget


def setup_standard_line_input(widget, *, fixed_width: int | None = None):
    widget.setAlignment(Qt.AlignmentFlag.AlignLeft)
    widget.setFixedHeight(FIELD_HEIGHT)
    widget.setMinimumWidth(0)
    if fixed_width is not None:
        widget.setFixedWidth(fixed_width)
        widget.setSizePolicy(QSizePolicy.Policy.Fixed, QSizePolicy.Policy.Fixed)
    else:
        widget.setMaximumWidth(16777215)
        widget.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)
    apply_standard_field_style(widget)
    return widget


def setup_standard_spin_input(widget, *, fixed_width: int | None = None):
    widget.setFixedHeight(FIELD_HEIGHT)
    widget.setMinimumWidth(0)
    try:
        line_edit = widget.lineEdit()
        if line_edit is not None:
            line_edit.setAlignment(Qt.AlignmentFlag.AlignLeft)
    except Exception as error:
        _log_ignored_error("setup_standard_spin_input", error)
    if fixed_width is not None:
        widget.setFixedWidth(fixed_width)
        widget.setSizePolicy(QSizePolicy.Policy.Fixed, QSizePolicy.Policy.Fixed)
    else:
        widget.setMaximumWidth(16777215)
        widget.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)
    apply_standard_field_style(widget)
    return widget


def setup_standard_header_dropdown(widget):
    widget.setPopupMode(QToolButton.ToolButtonPopupMode.InstantPopup)
    widget.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonTextOnly)
    widget.setFixedHeight(FIELD_HEIGHT)
    widget.setMinimumWidth(0)
    widget.setMaximumWidth(16777215)
    widget.setSizePolicy(QSizePolicy.Policy.Maximum, QSizePolicy.Policy.Fixed)
    apply_standard_field_style(widget)
    return widget


def setup_standard_form_label(widget, *, align: Qt.AlignmentFlag = Qt.AlignmentFlag.AlignLeft):
    widget.setAlignment(align | Qt.AlignmentFlag.AlignVCenter)
    widget.setWordWrap(True)
    widget.setStyleSheet(STANDARD_FORM_LABEL_STYLE)
    return widget


def setup_clickable_checkbox_label(label: QLabel, checkbox, *, tooltip: str = "") -> QLabel:
    """Связывает подпись с чекбоксом без дублирования обработчиков мыши."""
    label.setAlignment(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter)
    label.setCursor(Qt.CursorShape.PointingHandCursor)
    label.setProperty("clickableCheckboxLabel", True)
    if tooltip:
        label.setToolTip(tooltip)

    def toggle_checkbox(event):
        if event.button() == Qt.MouseButton.LeftButton and checkbox.isEnabled():
            checkbox.toggle()
            event.accept()

    label.mouseReleaseEvent = toggle_checkbox
    return label


class _ElidingChoiceButton(QPushButton):
    def paintEvent(self, event) -> None:
        option = QStyleOptionButton()
        self.initStyleOption(option)
        content = self.style().subElementRect(QStyle.SubElement.SE_PushButtonContents, option, self)
        option.text = option.fontMetrics.elidedText(option.text, Qt.TextElideMode.ElideRight, max(0, content.width()))
        painter = QStylePainter(self)
        painter.drawControl(QStyle.ControlElement.CE_PushButton, option)


class ChoiceButtons(QWidget):
    """Группа коротких вариантов с одним выбранным значением."""

    currentIndexChanged = Signal(int)
    currentTextChanged = Signal(str)

    def __init__(
        self,
        choices: tuple[tuple[str, str | int], ...],
        *,
        accessible_name: str = "",
        current: int = 0,
        spacing: int = 0,
        previews: tuple[QIcon, ...] = (),
        elide_text: bool = False,
    ):
        super().__init__()
        self._choices = choices
        self.setObjectName("choice_buttons")
        horizontal_policy = QSizePolicy.Policy.Ignored if elide_text else QSizePolicy.Policy.Preferred
        self.setSizePolicy(horizontal_policy, QSizePolicy.Policy.Fixed)
        self.setAccessibleName(accessible_name)
        self._group = QButtonGroup(self)
        layout = QHBoxLayout(self)
        layout.setContentsMargins(*(MARGINS_NONE if previews else (2, 0, 2, 0)))
        layout.setSpacing(spacing if previews else 0)
        for index, (label, _) in enumerate(choices):
            if previews:
                button = QToolButton()
                button.setObjectName("theme_preview")
                button.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonTextUnderIcon)
                button.setText(label)
                button.setIcon(previews[index])
                button.setIconSize(QSize(142, 44))
                button.setFixedHeight(76)
            else:
                button = _ElidingChoiceButton(label) if elide_text else QPushButton(label)
                if elide_text:
                    button.setToolTip(label)
                button.setObjectName("choice_button")
                button.setFixedHeight(FIELD_HEIGHT)
            button.setCheckable(True)
            button.setCursor(Qt.CursorShape.PointingHandCursor)
            button.setSizePolicy(QSizePolicy.Policy.Ignored, QSizePolicy.Policy.Fixed)
            self._group.addButton(button, index)
            layout.addWidget(button, 1)
        self.setCurrentIndex(current)
        self._selection_position = float(self.currentIndex())
        self._selection_animation = None
        if not previews:
            self._selection_animation = QVariantAnimation(self, duration=170)
            self._selection_animation.setEasingCurve(QEasingCurve.Type.OutCubic)
            self._selection_animation.valueChanged.connect(self._move_selection)
        self.setFocusProxy(self._group.checkedButton())
        self._group.idToggled.connect(self._on_choice_toggled)

    def minimumSizeHint(self) -> QSize:
        buttons = self._group.buttons()
        width = max(button.sizeHint().width() for button in buttons)
        layout = self.layout()
        margins = layout.contentsMargins()
        width = width * len(buttons) + layout.spacing() * (len(buttons) - 1)
        return QSize(width + margins.left() + margins.right(), buttons[0].height())

    def sizeHint(self) -> QSize:
        return self.minimumSizeHint()

    def _on_choice_toggled(self, index: int, checked: bool) -> None:
        if checked:
            self.setFocusProxy(self._group.button(index))
            if self._selection_animation is not None:
                animation = self._selection_animation
                animation.stop()
                if self.isVisible() and self._selection_position >= 0:
                    animation.setStartValue(self._selection_position)
                    animation.setEndValue(float(index))
                    animation.start()
                else:
                    self._move_selection(float(index))
            self.currentIndexChanged.emit(index)
            self.currentTextChanged.emit(self._choices[index][0])

    def _move_selection(self, position: float) -> None:
        self._selection_position = position
        self.update()

    def paintEvent(self, event) -> None:
        super().paintEvent(event)
        if self._selection_animation is None:
            return

        segments = [QRectF(button.geometry()) for button in self._group.buttons()]
        field = QRectF(0, segments[0].top(), self.width(), segments[0].height())
        palette = standard_palette(resolve_widget_theme_mode(self))
        enabled = self.isEnabled()
        border = QColor(palette["border" if enabled else "disabled_border"])
        painter = QPainter(self)
        painter.setRenderHint(QPainter.RenderHint.Antialiasing)
        painter.setPen(border)
        painter.setBrush(QColor(palette["bg"]))
        painter.drawRoundedRect(field.adjusted(0.5, 0.5, -0.5, -0.5), 6, 6)
        for segment in sorted(segments, key=QRectF.left)[1:]:
            painter.drawLine(QLineF(segment.left(), field.top() + 6, segment.left(), field.bottom() - 6))

        if self._selection_position >= 0:
            index = int(self._selection_position)
            fraction = self._selection_position - index
            start = segments[index]
            end = segments[min(index + 1, len(segments) - 1)]
            left = start.left() + (end.left() - start.left()) * fraction
            width = start.width() + (end.width() - start.width()) * fraction
            highlight = QRectF(left, start.top(), width, start.height()).adjusted(0.5, 2.5, -0.5, -2.5)
            painter.setPen(QColor(palette["accent"]) if enabled else border)
            painter.setBrush(QColor(palette["inactive_accent" if enabled else "bg"]))
            painter.drawRoundedRect(highlight, 4, 4)

    def currentIndex(self) -> int:
        return self._group.checkedId()

    def currentText(self) -> str:
        return self._choices[self.currentIndex()][0]

    def currentData(self) -> str | int:
        return self._choices[self.currentIndex()][1]

    def findData(self, value: str | int) -> int:
        return next((index for index, (_, data) in enumerate(self._choices) if data == value), -1)

    def set_choice_tooltip(self, value: str | int, text: str) -> None:
        button = self._group.button(self.findData(value))
        if button is not None:
            button.setToolTip(text)

    def setCurrentIndex(self, index: int) -> None:
        button = self._group.button(int(index))
        if button is not None:
            button.setChecked(True)

    def setCurrentText(self, text: str) -> None:
        index = next((index for index, (label, _) in enumerate(self._choices) if label == text), -1)
        self.setCurrentIndex(index)


class MenuLikeComboBox(QToolButton):
    """Выпадающее поле Qt с обычными командами меню и одним выбранным пунктом."""

    currentIndexChanged = Signal(int)
    currentTextChanged = Signal(str)

    def __init__(
        self, parent=None, *, show_value_tooltip=True, placeholder_text: str = "", preferred_width: int | None = None
    ):
        super().__init__(parent)
        self._show_value_tooltip = show_value_tooltip
        self._placeholder_text = placeholder_text
        self._preferred_width = preferred_width
        self.setObjectName("menu_like_combo")
        self.setPopupMode(QToolButton.ToolButtonPopupMode.InstantPopup)
        self.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonTextOnly)
        self.setMinimumWidth(0)
        # Длинное название не должно растягивать панель. Qt может сжать поле, а полный текст есть в меню.
        self.setSizePolicy(QSizePolicy.Policy.Ignored, QSizePolicy.Policy.Fixed)
        self._items = []
        self._current_index = -1
        self._menu = StandardPopupMenu(self)
        self._action_group = QActionGroup(self)
        self._action_group.setExclusive(True)
        setup_standard_popup_menu(self._menu)
        self._menu.setObjectName("menu_like_combo_popup")
        self._menu.aboutToShow.connect(self._sync_popup_width)
        self._menu.aboutToShow.connect(self._mark_menu_open)
        self._menu.aboutToHide.connect(self._mark_menu_closed)
        self.setMenu(self._menu)
        self.setText(placeholder_text)

    def _sync_popup_width(self):
        sync_standard_menu_width(self._menu, self)
        actions = self._menu.actions()
        if 0 <= self._current_index < len(actions):
            self._menu.setActiveAction(actions[self._current_index])

    def _mark_menu_open(self):
        self.setProperty("menuOpen", True)
        _refresh_widget_style(self)

    def _mark_menu_closed(self):
        self.setProperty("menuOpen", False)
        _refresh_widget_style(self)

    def minimumSizeHint(self):
        hint = super().minimumSizeHint()
        return QSize(0, max(FIELD_HEIGHT, hint.height()))

    def sizeHint(self):
        hint = super().sizeHint()
        # Начальная ширина должна быть удобной, но не должна заставлять узкую
        # боковую панель выходить за доступные границы.
        width = self._preferred_width if self._preferred_width is not None else min(max(120, hint.width()), 180)
        return QSize(width, max(FIELD_HEIGHT, hint.height()))

    def paintEvent(self, event):
        option = QStyleOptionToolButton()
        self.initStyleOption(option)
        text = option.text
        option.text = ""

        painter = QStylePainter(self)
        painter.drawComplexControl(QStyle.ComplexControl.CC_ToolButton, option)

        # В узкой панели оставляем место под стрелку меню и сокращаем только
        # отображаемый текст. Полное значение остаётся доступно в подсказке и меню.
        text_rect = self.rect().adjusted(10, 0, -24, 0)
        caption = fit_caption(text, painter.fontMetrics(), text_rect.width())
        painter.drawItemText(
            text_rect,
            int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter),
            option.palette,
            self.isEnabled(),
            caption,
            self.foregroundRole(),
        )
        draw_dropdown_arrow(painter, self)

    def clear(self):
        self._items = []
        self._current_index = -1
        self._menu.clear()
        self.setText(self._placeholder_text)
        self.setToolTip("")

    def addItem(self, text: str, user_data=None, *, icon_name: str = ""):
        idx = len(self._items)
        self._items.append((text, user_data))
        action = self._menu.add_command(text, icon_name=icon_name)
        action.setCheckable(True)
        self._action_group.addAction(action)
        action.triggered.connect(lambda _checked=False, i=idx: self.setCurrentIndex(i))
        if self._current_index < 0 and not self._placeholder_text:
            self.setCurrentIndex(0)

    def addItems(self, items):
        for text in items:
            self.addItem(str(text))

    def currentIndex(self) -> int:
        return self._current_index

    def currentText(self) -> str:
        if 0 <= self._current_index < len(self._items):
            return self._items[self._current_index][0]
        return ""

    def currentData(self):
        if 0 <= self._current_index < len(self._items):
            return self._items[self._current_index][1]
        return None

    def findText(self, text: str) -> int:
        target = str(text)
        for i, (t, _d) in enumerate(self._items):
            if t == target:
                return i
        return -1

    def findData(self, user_data) -> int:
        for i, (_t, data) in enumerate(self._items):
            if data == user_data:
                return i
        return -1

    def setCurrentIndex(self, index: int):
        index = int(index)
        if index < 0 or index >= len(self._items):
            return
        if self._current_index == index:
            return
        self._current_index = index
        self._menu.actions()[index].setChecked(True)
        text = self._items[index][0]
        self.setText(text)
        if self._show_value_tooltip:
            self.setToolTip(text)
        self.currentIndexChanged.emit(index)
        self.currentTextChanged.emit(text)

    def setCurrentText(self, text: str):
        idx = self.findText(text)
        if idx >= 0:
            self.setCurrentIndex(idx)


class MenuWidthButton(MenuLikeComboBox):
    """Выделяет кнопке столько места, сколько нужно её выпадающему меню."""

    def sizeHint(self):
        hint = super().sizeHint()
        menu = self.menu()
        if menu is not None:
            hint.setWidth(max(hint.width(), menu.sizeHint().width()))
        return hint
