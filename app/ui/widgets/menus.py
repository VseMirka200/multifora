"""Выпадающие меню, управление геометрией и прокруткой."""

from PySide6.QtCore import (
    QAbstractAnimation,
    QEasingCurve,
    QEvent,
    QPropertyAnimation,
    QRect,
    QSize,
    Qt,
)
from PySide6.QtGui import (
    QAction,
    QColor,
    QIcon,
    QPainter,
    QPen,
)
from PySide6.QtWidgets import (
    QAbstractItemView,
    QLabel,
    QListWidget,
    QListWidgetItem,
    QMenu,
    QSizePolicy,
    QStyle,
    QStyleOptionMenuItem,
    QStylePainter,
    QWidget,
    QWidgetAction,
)

from app.infrastructure.app_data import _log_ignored_error
from app.ui.theme.control_styles import (
    FIELD_HEIGHT,
)
from app.ui.theme.icons import button_icon
from app.ui.theme.palette import standard_palette
from app.ui.theme.typography import fit_caption
from app.ui.widgets.theme import _refresh_widget_style, resolve_widget_theme_mode


def sync_standard_menu_width(menu: QMenu, anchor_widget: QWidget):
    if menu is None or anchor_widget is None:
        return
    adjust_to_screen = getattr(menu, "adjust_to_available_screen", None)
    if callable(adjust_to_screen):
        adjust_to_screen(anchor_widget)
    width = anchor_widget.width()
    if width <= 0:
        width = anchor_widget.sizeHint().width()
    width = max(width, int(menu.property("preferredPopupWidth") or 0))
    filter_list = getattr(menu, "filter_list", None)
    menu.ensurePolished()
    metrics = menu.fontMetrics()
    command_padding = 44 if filter_list is not None else 64
    for action in menu.actions():
        if isinstance(action, QWidgetAction):
            widget = action.defaultWidget()
            if filter_list is not None and widget is not None and widget is not filter_list:
                width = max(width, widget.sizeHint().width() + 2)
        elif action.text():
            text = action.property("fullText") or action.text().replace("&&", "&")
            width = max(width, metrics.horizontalAdvance(text) + command_padding)
    if filter_list is not None:
        # Отступы пункта, флажок и рамка меню.
        item_padding = 42
        if filter_list.verticalScrollBarPolicy() == Qt.ScrollBarPolicy.ScrollBarAlwaysOn:
            item_padding += filter_list.verticalScrollBar().sizeHint().width()
        item_metrics = filter_list.fontMetrics()
        for row in range(filter_list.count()):
            width = max(width, item_metrics.horizontalAdvance(filter_list.item(row).text()) + item_padding)
    screen = anchor_widget.screen()
    if screen is not None:
        width = min(width, max(1, screen.availableGeometry().width() - 16))
    menu.setSizePolicy(QSizePolicy.Policy.Fixed, QSizePolicy.Policy.Fixed)
    menu.setFixedWidth(width)
    if filter_list is not None:
        # Список Qt сам просит место по самому длинному пункту. Задаём ему ширину меню,
        # чтобы полоса прокрутки не ушла за правый край.
        filter_list.setFixedWidth(max(1, width - 2))


def setup_standard_popup_menu(menu: QMenu):
    """Настраивает прозрачный фон за скруглёнными углами меню."""
    if menu is not None:
        # Без системной рамки Windows показывает прозрачные углы меню.
        menu.setWindowFlag(Qt.WindowType.FramelessWindowHint, True)
        menu.setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground, True)
        menu.setToolTipsVisible(True)
    return menu


class StandardPopupMenu(QMenu):
    """Общие геометрия, отметки, иконки и раскрытие меню по кнопке."""

    ICON_SIZE = QSize(18, 18)

    def __init__(self, anchor: QWidget | None = None, *, theme_widget: QWidget | None = None):
        super().__init__(anchor)
        self.anchor = anchor
        self.theme_widget = theme_widget or anchor
        self.setObjectName("menu_like_combo_popup")
        self._pressed_action = None
        self._anchor_press_timestamp = None
        if anchor is not None:
            anchor.installEventFilter(self)
        setup_standard_popup_menu(self)
        self.aboutToShow.connect(self._prepare_popup)
        self.aboutToHide.connect(lambda: self._set_open(False))

    def add_command(self, text: str, *, icon_name: str = "", tooltip: str = "") -> QAction:
        action = self.addAction(text.replace("&", "&&"))
        action.setProperty("fullText", text)
        action.setProperty("menuIconName", icon_name)
        action.setToolTip(tooltip or text)
        return action

    def _set_open(self, value: bool) -> None:
        if self.anchor is None:
            return
        self.anchor.setProperty("menuOpen", value)
        _refresh_widget_style(self.anchor)

    def _prepare_popup(self) -> None:
        mode = resolve_widget_theme_mode(self.theme_widget)
        for action in self.actions():
            name = action.property("menuIconName")
            if name:
                action.setIcon(button_icon(str(name), mode, "secondary"))
        sync_standard_menu_width(self, self.anchor)
        self._set_open(True)

    def showEvent(self, event):
        super().showEvent(event)
        if self.anchor is None:
            return
        screen = self.anchor.screen()
        if screen is None:
            return
        available = screen.availableGeometry().adjusted(8, 8, -8, -8)
        origin = self.anchor.mapToGlobal(self.anchor.rect().topLeft())
        below = origin.y() + self.anchor.height()
        height = min(self.height(), available.height())
        self.resize(min(self.width(), available.width()), height)
        y = below if below + height <= available.bottom() + 1 else origin.y() - height
        y = max(available.top(), min(y, available.bottom() + 1 - height))
        x = max(available.left(), min(origin.x(), available.right() + 1 - self.width()))
        self.move(x, y)

    def eventFilter(self, watched, event):
        if watched is self.anchor and event.type() in (QEvent.Type.MouseButtonPress, QEvent.Type.MouseButtonDblClick):
            timestamp = self._anchor_press_timestamp
            self._anchor_press_timestamp = None
            if event.button() == Qt.MouseButton.LeftButton and event.timestamp() == timestamp:
                event.accept()
                return True
        return super().eventFilter(watched, event)

    def mousePressEvent(self, event):
        if (
            event.button() == Qt.MouseButton.LeftButton
            and self.anchor is not None
            and self.anchor.rect().contains(self.anchor.mapFromGlobal(event.globalPosition().toPoint()))
        ):
            # После закрытия меню Qt может повторно передать это нажатие кнопке, которая его открыла.
            self._anchor_press_timestamp = event.timestamp()
            event.accept()
            self.close()
            return
        self._pressed_action = self.actionAt(event.position().toPoint())
        super().mousePressEvent(event)

    def mouseReleaseEvent(self, event):
        action = self.actionAt(event.position().toPoint())
        if (
            event.button() == Qt.MouseButton.LeftButton
            and action is not None
            and action is self._pressed_action
            and action.isEnabled()
            and action.property("keepOpen")
        ):
            action.trigger()
            event.accept()
            return
        super().mouseReleaseEvent(event)

    def keyPressEvent(self, event):
        action = self.activeAction()
        if (
            event.key() in (Qt.Key.Key_Return, Qt.Key.Key_Enter, Qt.Key.Key_Space)
            and action is not None
            and action.isEnabled()
            and action.property("keepOpen")
        ):
            action.trigger()
            event.accept()
            return
        super().keyPressEvent(event)

    def paintEvent(self, event):
        super().paintEvent(event)
        painter = QStylePainter(self)
        palette = standard_palette(resolve_widget_theme_mode(self.theme_widget))
        actions = self.actions()
        has_checks = any(action.isCheckable() for action in actions)
        has_icons = any(not action.icon().isNull() for action in actions)
        for action in actions:
            row = self.actionGeometry(action)
            row.setRight(min(row.right(), self.width() - 2))
            if isinstance(action, QWidgetAction) or action.isSeparator() or not row.intersects(event.rect()):
                continue
            option = QStyleOptionMenuItem()
            self.initStyleOption(option, action)
            option.rect = row
            option.text = ""
            option.icon = QIcon()
            option.checkType = QStyleOptionMenuItem.CheckType.NotCheckable
            option.checked = False
            painter.drawControl(QStyle.ControlElement.CE_MenuItem, option)
            painter.setFont(option.font)
            painter.setPen(QColor(palette["fg"] if action.isEnabled() else palette["disabled_fg"]))
            left = row.left() + 8
            if has_checks:
                if action.isChecked():
                    painter.save()
                    painter.setRenderHint(QPainter.RenderHint.Antialiasing)
                    painter.setPen(QPen(painter.pen().color(), 1.65))
                    y = row.center().y()
                    painter.drawLine(left + 2, y, left + 6, y + 4)
                    painter.drawLine(left + 6, y + 4, left + 13, y - 4)
                    painter.restore()
                left += 22
            if has_icons:
                icon_rect = QRect(left, row.center().y() - 8, 18, 18)
                action.icon().paint(
                    painter,
                    icon_rect,
                    Qt.AlignmentFlag.AlignCenter,
                    QIcon.Mode.Normal if action.isEnabled() else QIcon.Mode.Disabled,
                )
                left += 24
            text_rect = row.adjusted(left - row.left(), 0, -8, 0)
            text = action.property("fullText") or action.text().replace("&&", "&")
            label, separator, shortcut = str(text).partition("\t")
            shortcut_width = painter.fontMetrics().horizontalAdvance(shortcut) if separator else 0
            label_rect = text_rect.adjusted(0, 0, -(shortcut_width + (16 if separator else 0)), 0)
            label = fit_caption(label, painter.fontMetrics(), label_rect.width())
            painter.drawText(label_rect, Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter, label)
            if separator:
                painter.setPen(QColor(palette["disabled_fg"]))
                painter.drawText(text_rect, Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter, shortcut)


class SmoothScrollListWidget(QListWidget):
    """Список с мягкой прокруткой обычным колесом мыши."""

    def __init__(self, parent=None):
        super().__init__(parent)
        self.setTextElideMode(Qt.TextElideMode.ElideNone)
        self._scroll_animation = QPropertyAnimation(self.verticalScrollBar(), b"value", self)
        self._scroll_animation.setDuration(180)
        self._scroll_animation.setEasingCurve(QEasingCurve.Type.OutCubic)

    def _animate_scroll_steps(self, steps: float) -> None:
        scroll_bar = self.verticalScrollBar()
        current_value = scroll_bar.value()
        if self._scroll_animation.state() == QAbstractAnimation.State.Running:
            base_value = int(self._scroll_animation.endValue())
        else:
            base_value = current_value
        target_value = round(base_value - steps * FIELD_HEIGHT)
        target_value = max(scroll_bar.minimum(), min(scroll_bar.maximum(), target_value))
        self._scroll_animation.stop()
        self._scroll_animation.setStartValue(current_value)
        self._scroll_animation.setEndValue(target_value)
        self._scroll_animation.start()

    def wheelEvent(self, event) -> None:
        # Тачпад уже передаёт плавное попиксельное смещение — не заменяем его.
        if not event.pixelDelta().isNull():
            super().wheelEvent(event)
            return
        angle_delta = event.angleDelta().y()
        if angle_delta == 0:
            super().wheelEvent(event)
            return
        self._animate_scroll_steps(angle_delta / 120.0)
        event.accept()


class ScrollableFilterMenu(StandardPopupMenu):
    """Компактное меню с прокручиваемым списком переключаемых действий."""

    def __init__(self, parent=None, *, max_visible_items: int = 8, title: str = ""):
        super().__init__(parent)
        self._preferred_visible_items = max(1, int(max_visible_items))
        self._filter_actions: list[QAction] = []
        self._filter_items: dict[QAction, QListWidgetItem] = {}
        self._filter_list: SmoothScrollListWidget | None = None
        self._heading = None
        if title:
            self._heading = QLabel(title)
            self._heading.setObjectName("queue_filter_heading")
            self.setAccessibleName(title)
            header = QWidgetAction(self)
            header.setDefaultWidget(self._heading)
            self.addAction(header)
            self.addSeparator()

    def _ensure_filter_list(self) -> SmoothScrollListWidget:
        if self._filter_list is not None:
            return self._filter_list

        filter_list = SmoothScrollListWidget(self)
        filter_list.setObjectName("scrollable_filter_list")
        filter_list.setSelectionMode(QAbstractItemView.SelectionMode.NoSelection)
        filter_list.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        filter_list.setVerticalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAsNeeded)
        filter_list.setVerticalScrollMode(QAbstractItemView.ScrollMode.ScrollPerPixel)
        filter_list.setToolTip("Прокручивайте список колесом мыши")
        filter_list.setSpacing(0)
        filter_list.setMinimumWidth(0)
        filter_list.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)
        filter_list.itemClicked.connect(self._toggle_filter_item)

        widget_action = QWidgetAction(self)
        widget_action.setDefaultWidget(filter_list)
        super().addAction(widget_action)

        self._filter_list = filter_list
        return filter_list

    @property
    def filter_list(self) -> SmoothScrollListWidget | None:
        return self._filter_list

    def add_filter_action(self, action: QAction) -> QAction:
        filter_list = self._ensure_filter_list()
        action.setParent(self)
        item = QListWidgetItem()
        item.setSizeHint(QSize(0, FIELD_HEIGHT))
        filter_list.addItem(item)
        self._filter_actions.append(action)
        self._filter_items[action] = item
        action.toggled.connect(lambda _checked=False, target=action: self._sync_filter_item(target))
        action.changed.connect(lambda target=action: self._sync_filter_item(target))
        self._sync_filter_item(action)
        self._update_filter_list_height()
        return action

    def _sync_filter_item(self, action: QAction) -> None:
        item = self._filter_items.get(action)
        if item is None:
            return
        item.setText(action.text())
        item.setCheckState(Qt.CheckState.Checked if action.isChecked() else Qt.CheckState.Unchecked)
        flags = Qt.ItemFlag.ItemIsEnabled | Qt.ItemFlag.ItemIsSelectable
        if not action.isEnabled():
            flags = Qt.ItemFlag.NoItemFlags
        item.setFlags(flags)

    def sync_filter_items(self) -> None:
        """Обновляет видимые отметки после группового изменения действий."""
        for action in self._filter_actions:
            self._sync_filter_item(action)

    def _toggle_filter_item(self, item: QListWidgetItem) -> None:
        if self._filter_list is None:
            return
        row = self._filter_list.row(item)
        if 0 <= row < len(self._filter_actions):
            action = self._filter_actions[row]
            if action.isEnabled():
                action.trigger()

    def _visible_row_count(self, available_popup_height: int | None = None) -> int:
        action_count = len(self._filter_actions)
        if action_count <= 0:
            return 1
        visible_limit = self._preferred_visible_items
        if available_popup_height is not None:
            # Верхние команды, разделители, рамка и небольшой запас меню.
            command_count = sum(
                1 for action in self.actions() if not isinstance(action, QWidgetAction) and not action.isSeparator()
            )
            reserved_height = FIELD_HEIGHT * command_count + 16
            if self._heading is not None:
                reserved_height += self._heading.sizeHint().height()
            usable_height = max(FIELD_HEIGHT * 2, available_popup_height - reserved_height)
            visible_limit = min(visible_limit, max(2, usable_height // FIELD_HEIGHT))
        return max(1, min(action_count, visible_limit))

    def adjust_to_available_screen(self, anchor_widget: QWidget) -> None:
        if self._filter_list is None or anchor_widget is None:
            return
        try:
            screen = anchor_widget.screen()
            if screen is None:
                return
            available = screen.availableGeometry()
            top_left = anchor_widget.mapToGlobal(anchor_widget.rect().topLeft())
            bottom_right = anchor_widget.mapToGlobal(anchor_widget.rect().bottomRight())
            space_above = max(0, top_left.y() - available.top())
            space_below = max(0, available.bottom() - bottom_right.y())
            self._update_filter_list_height(max(space_above, space_below))
        except Exception as error:
            _log_ignored_error("ScrollableFilterMenu.adjust_to_available_screen", error)

    def _update_filter_list_height(self, available_popup_height: int | None = None) -> None:
        if self._filter_list is None:
            return
        visible_items = self._visible_row_count(available_popup_height)
        self._filter_list.setFixedHeight(max(1, visible_items) * FIELD_HEIGHT + 2)
        can_scroll = len(self._filter_actions) > visible_items
        self._filter_list.setVerticalScrollBarPolicy(
            Qt.ScrollBarPolicy.ScrollBarAlwaysOn if can_scroll else Qt.ScrollBarPolicy.ScrollBarAlwaysOff
        )
