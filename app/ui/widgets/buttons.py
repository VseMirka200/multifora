"""Кнопки действий, вариантов оформления и фильтрации."""

from PySide6.QtCore import (
    QRect,
    Qt,
)
from PySide6.QtGui import (
    QColor,
    QIcon,
    QPainter,
    QPainterPath,
    QPen,
)
from PySide6.QtWidgets import (
    QAbstractButton,
    QPushButton,
    QSizePolicy,
    QStyle,
    QStyleOptionButton,
    QStyleOptionToolButton,
    QStylePainter,
    QToolButton,
    QWidget,
)

from app.infrastructure.app_data import _log_ignored_error
from app.ui.palette import standard_palette
from app.ui.ui_icons import UI_ICON_SIZE, apply_button_icon
from app.ui.ui_styles import (
    ACTION_BUTTON_HEIGHT,
    build_standard_button_style,
)
from app.ui.widgets.theme import _refresh_widget_style, resolve_widget_theme_mode


def refresh_standard_button_styles(root: QWidget):
    if root is None:
        return root
    mode = resolve_widget_theme_mode(root)
    try:
        for widget in root.findChildren(QAbstractButton):
            role = widget.property("buttonVariant")
            if not role:
                continue
            widget.setStyleSheet(build_standard_button_style(mode, str(role)))
            apply_button_icon(widget, mode)
            _refresh_widget_style(widget)
    except Exception as error:
        _log_ignored_error("refresh_standard_button_styles", error)
    return root


def setup_standard_action_button(
    widget,
    *,
    variant: str | None = None,
    expand: bool = True,
    icon_name: str | None = None,
):
    role = variant or widget.property("buttonVariant") or "secondary"
    widget.setFixedHeight(ACTION_BUTTON_HEIGHT)
    widget.setMinimumWidth(0)
    widget.setMaximumWidth(16777215)
    widget.setSizePolicy(
        QSizePolicy.Policy.Expanding if expand else QSizePolicy.Policy.Maximum,
        QSizePolicy.Policy.Fixed,
    )
    widget.setProperty("buttonVariant", role)
    if icon_name is not None:
        widget.setProperty("buttonIconName", icon_name)
    widget.setCursor(Qt.CursorShape.PointingHandCursor)
    if role == "primary" and not widget.objectName():
        widget.setObjectName("convert_btn")
    elif role == "danger" and not widget.objectName():
        widget.setObjectName("cancel_operation_btn")
    if isinstance(widget, QPushButton):
        widget.setFlat(False)
    widget.setStyleSheet(build_standard_button_style(resolve_widget_theme_mode(widget), role))
    apply_button_icon(widget, resolve_widget_theme_mode(widget))
    _refresh_widget_style(widget)
    return widget


def setup_standard_primary_button(
    widget,
    *,
    expand: bool = True,
    icon_name: str | None = None,
):
    return setup_standard_action_button(
        widget,
        variant="primary",
        expand=expand,
        icon_name=icon_name,
    )


def setup_standard_danger_button(
    widget,
    *,
    expand: bool = True,
    icon_name: str | None = None,
):
    return setup_standard_action_button(
        widget,
        variant="danger",
        expand=expand,
        icon_name=icon_name,
    )


def setup_standard_secondary_button(
    widget,
    *,
    expand: bool = True,
    icon_name: str | None = None,
):
    return setup_standard_action_button(widget, expand=expand, icon_name=icon_name)


def draw_dropdown_arrow(painter, widget):
    """Одинаковый индикатор раскрытия для полей, фильтров и кнопок."""
    palette = standard_palette(resolve_widget_theme_mode(widget))
    painter.save()
    painter.setRenderHint(QPainter.RenderHint.Antialiasing)
    painter.setPen(QPen(QColor(palette["fg"] if widget.isEnabled() else palette["disabled_fg"]), 1.4))
    x, y = widget.width() - 12, widget.height() // 2
    direction = -1 if widget.property("menuOpen") else 1
    painter.drawLine(x - 3, y - direction, x, y + direction * 2)
    painter.drawLine(x, y + direction * 2, x + 3, y - direction)
    painter.restore()


def draw_icon_caption(painter, rect, icon, icon_size, text, enabled, *, align_left=False, text_y_offset=0):
    metrics = painter.fontMetrics()
    size = icon.actualSize(icon_size)
    offset = 0 if size.isEmpty() else size.width() + 5
    text = metrics.elidedText(text, Qt.TextElideMode.ElideRight, max(0, rect.width() - offset))
    glyphs = QPainterPath()
    glyphs.addText(0, 0, painter.font(), text)
    bounds = glyphs.boundingRect()
    width = offset + bounds.width()
    left = rect.left() if align_left else round(rect.x() + (rect.width() - width) / 2)
    if not size.isEmpty():
        icon_rect = QRect(0, 0, size.width(), size.height())
        icon_rect.moveCenter(rect.center())
        icon_rect.moveLeft(left)
        mode = QIcon.Mode.Normal if enabled else QIcon.Mode.Disabled
        icon.paint(painter, icon_rect, Qt.AlignmentFlag.AlignCenter, mode)
    glyphs.translate(left + offset - bounds.left(), rect.y() + rect.height() / 2 - bounds.center().y() + text_y_offset)
    painter.save()
    painter.setRenderHint(QPainter.RenderHint.Antialiasing)
    painter.fillPath(glyphs, painter.pen().brush())
    painter.restore()


class IconButton(QPushButton):
    _ARROW_SPACE = 18

    def __init__(self, *args, **kwargs):
        super().__init__(*args, **kwargs)
        self.setIconSize(UI_ICON_SIZE)

    def sizeHint(self):
        hint = super().sizeHint()
        has_popup = self.menu() is not None
        if self.icon().isNull() and not has_popup:
            return hint
        option = QStyleOptionButton()
        self.initStyleOption(option)
        option.rect.setSize(hint)
        content = self.style().subElementRect(QStyle.SubElement.SE_PushButtonContents, option, self)
        caption_width = self.fontMetrics().horizontalAdvance(self.text())
        icon_width = self.icon().actualSize(self.iconSize()).width()
        required = caption_width
        if icon_width:
            required += icon_width + 5
        if has_popup:
            required += self._ARROW_SPACE
        hint.setWidth(hint.width() + max(0, required - content.width()))
        return hint

    def paintEvent(self, event):
        has_popup = self.menu() is not None
        if self.icon().isNull() and not has_popup:
            return super().paintEvent(event)
        option = QStyleOptionButton()
        self.initStyleOption(option)
        option.icon = QIcon()
        option.text = ""
        painter = QStylePainter(self)
        painter.drawControl(QStyle.ControlElement.CE_PushButton, option)
        painter.setPen(option.palette.buttonText().color())
        rect = self.style().subElementRect(QStyle.SubElement.SE_PushButtonContents, option, self)
        if has_popup:
            rect.adjust(0, 0, -self._ARROW_SPACE, 0)
        draw_icon_caption(
            painter,
            rect,
            self.icon(),
            self.iconSize(),
            self.text(),
            self.isEnabled(),
            align_left=self.objectName() == "help_button",
            text_y_offset=1,
        )
        if has_popup:
            draw_dropdown_arrow(painter, self)


class FilterToolButton(QToolButton):
    """Кнопка фильтра с подписью слева и стрелкой меню справа."""

    def sizeHint(self):
        hint = super().sizeHint()
        text_width = self.fontMetrics().horizontalAdvance(self.text())
        hint.setWidth(max(hint.width(), text_width + 48))
        return hint

    def minimumSizeHint(self):
        return self.sizeHint()

    def paintEvent(self, event):
        option = QStyleOptionToolButton()
        self.initStyleOption(option)
        text = option.text
        option.text = ""
        icon = option.icon
        option.icon = QIcon()

        painter = QStylePainter(self)
        painter.drawComplexControl(QStyle.ComplexControl.CC_ToolButton, option)

        painter.setPen(option.palette.buttonText().color())
        draw_icon_caption(
            painter,
            self.rect().adjusted(12, 0, -22, 0),
            icon,
            option.iconSize,
            text,
            self.isEnabled(),
            align_left=True,
            text_y_offset=1,
        )
        draw_dropdown_arrow(painter, self)
