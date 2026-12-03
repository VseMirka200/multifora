"""Карточки справки и переключатель настроек."""

from PySide6.QtCore import QRectF, Qt
from PySide6.QtGui import QColor, QPainter, QPen
from PySide6.QtWidgets import (
    QCheckBox,
    QFrame,
    QHBoxLayout,
    QLabel,
    QPushButton,
    QScrollArea,
    QVBoxLayout,
    QWidget,
)

from app.ui.theme.control_styles import PAGE_SECTION_SPACING, SPACE_MD, SPACE_XS
from app.ui.theme.palette import standard_palette
from app.ui.widgets.theme import resolve_widget_theme_mode


class SettingsSwitch(QCheckBox):
    def __init__(self):
        super().__init__()
        height = 24
        self.setFixedSize(44, height)
        # Общий стиль ограничивает высоту QCheckBox и обрезает обводку переключателя.
        self.setStyleSheet(f"SettingsSwitch {{ min-height: {height}px; max-height: {height}px; }}")
        self.setCursor(Qt.CursorShape.PointingHandCursor)

    def hitButton(self, pos):
        return self.rect().contains(pos)

    def paintEvent(self, event):
        painter = QPainter(self)
        painter.setRenderHint(QPainter.RenderHint.Antialiasing)
        painter.setPen(Qt.PenStyle.NoPen)
        colors = standard_palette(resolve_widget_theme_mode(self))
        track = QRectF(0, 0, 38, 18)
        track.moveCenter(QRectF(self.rect()).center())
        track_color = "accent" if self.isChecked() and self.isEnabled() else "hover_border"
        painter.setBrush(QColor(colors[track_color]))
        painter.drawRoundedRect(track, 9, 9)
        painter.setBrush(QColor(colors["on_accent"]))
        thumb_x = track.right() - 16 if self.isChecked() else track.left() + 2
        painter.drawEllipse(QRectF(thumb_x, track.top() + 2, 14, 14))
        if self.hasFocus():
            painter.setPen(QPen(QColor(colors["accent"]), 1))
            painter.setBrush(Qt.BrushStyle.NoBrush)
            painter.drawRoundedRect(track.adjusted(-1.5, -1.5, 1.5, 1.5), 10.5, 10.5)


class SupportPage(QScrollArea):
    def __init__(self):
        super().__init__()
        self.setFrameShape(QFrame.Shape.NoFrame)
        self.setWidgetResizable(True)
        content = QWidget()
        self.setWidget(content)
        layout = QVBoxLayout(content)
        layout.setContentsMargins(0, 0, 0, 0)
        layout.setSpacing(PAGE_SECTION_SPACING)
        self.icons = {}
        self.arrows = []
        self.commands = {}

        for key, title, description in (
            ("guide", "Руководство", "Настройка операций и обработка файлов."),
            ("updates", "Проверить обновления", "Посмотреть, доступна ли новая версия."),
            ("save", "Журнал операций", "Посмотреть ход операций и сообщения об ошибках."),
            ("bug", "Сообщить об ошибке", "Описать проблему в работе приложения."),
            ("help", "О программе", "Версия и сведения о проекте."),
        ):
            layout.addWidget(self._create_card(key, title, description))
        layout.addStretch()

    def _create_card(self, key: str, title: str, description: str) -> QFrame:
        card = QFrame()
        card.setObjectName("support_card")
        rows = QVBoxLayout(card)
        rows.setContentsMargins(0, 0, 0, 0)
        rows.setSpacing(0)
        button = QPushButton()
        button.setObjectName("support_action")
        button.setFocusPolicy(Qt.FocusPolicy.TabFocus)
        button.setAccessibleName(title)
        button.setAccessibleDescription(description)
        button.setCursor(Qt.CursorShape.PointingHandCursor)
        row = self._row(button, key, title, description)
        arrow = QLabel()
        self.arrows.append(arrow)
        row.addWidget(arrow)
        for child in button.findChildren(QWidget):
            child.setAttribute(Qt.WidgetAttribute.WA_TransparentForMouseEvents)
        rows.addWidget(button)
        self.commands[key] = button
        return card

    def _row(self, widget, key, title, description):
        row = QHBoxLayout(widget)
        row.setContentsMargins(10, SPACE_MD, 10, SPACE_MD)
        row.setSpacing(PAGE_SECTION_SPACING)
        widget.setMinimumHeight(56)
        icon = QLabel()
        icon.setObjectName("support_icon")
        icon.setFixedSize(36, 36)
        icon.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.icons[key] = icon
        row.addWidget(icon)
        labels = QVBoxLayout()
        labels.setSpacing(SPACE_XS)
        heading = QLabel(title)
        heading.setObjectName("support_title")
        labels.addWidget(heading)
        hint = QLabel(description)
        hint.setProperty("sectionHint", True)
        hint.setWordWrap(True)
        labels.addWidget(hint)
        row.addLayout(labels, 1)
        return row
