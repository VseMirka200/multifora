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

from app.ui.palette import standard_palette
from app.ui.typography import SECTION_PX
from app.ui.ui_styles import SPACE_LG, SPACE_SM, SPACE_XS
from app.ui.widgets.theme import resolve_widget_theme_mode


class SettingsSwitch(QCheckBox):
    def __init__(self):
        super().__init__()
        height = 28
        self.setFixedSize(52, height)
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
        track = QRectF(0, 0, 46, 22)
        track.moveCenter(QRectF(self.rect()).center())
        track_color = "accent" if self.isChecked() and self.isEnabled() else "hover_border"
        painter.setBrush(QColor(colors[track_color]))
        painter.drawRoundedRect(track, 11, 11)
        painter.setBrush(QColor(colors["on_accent"]))
        thumb_x = track.right() - 19 if self.isChecked() else track.left() + 3
        painter.drawEllipse(QRectF(thumb_x, track.top() + 3, 16, 16))
        if self.hasFocus():
            painter.setPen(QPen(QColor(colors["accent"]), 1))
            painter.setBrush(Qt.BrushStyle.NoBrush)
            painter.drawRoundedRect(track.adjusted(-1.5, -1.5, 1.5, 1.5), 12.5, 12.5)


class SupportPage(QScrollArea):
    def __init__(self):
        super().__init__()
        self.setFrameShape(QFrame.Shape.NoFrame)
        self.setWidgetResizable(True)
        content = QWidget()
        self.setWidget(content)
        layout = QVBoxLayout(content)
        layout.setContentsMargins(0, 0, 0, 0)
        layout.setSpacing(SPACE_LG)
        self.icons = {}
        self.commands = {}

        layout.addWidget(self._create_card((("guide", "Руководство", "Настройка операций и обработка файлов."),)))
        layout.addWidget(
            self._create_card(
                (
                    ("updates", "Проверить обновления", "Посмотреть, доступна ли новая версия."),
                    ("save", "Журнал операций", "Посмотреть ход операций и сообщения об ошибках."),
                    ("bug", "Сообщить об ошибке", "Описать проблему в работе приложения."),
                    ("help", "О программе", "Версия и сведения о проекте."),
                )
            )
        )
        layout.addStretch()

    def _create_card(self, commands: tuple[tuple[str, str, str], ...]) -> QFrame:
        card = QFrame()
        card.setObjectName("support_card")
        rows = QVBoxLayout(card)
        rows.setContentsMargins(0, 0, 0, 0)
        rows.setSpacing(0)
        for index, (key, title, description) in enumerate(commands):
            if index:
                line = QFrame()
                line.setObjectName("section_line")
                line.setFixedHeight(1)
                rows.addWidget(line)
            button = QPushButton()
            button.setObjectName("support_action")
            button.setProperty("firstSupportAction", index == 0)
            button.setProperty("lastSupportAction", index == len(commands) - 1)
            button.setFocusPolicy(Qt.FocusPolicy.TabFocus)
            button.setAccessibleName(title)
            button.setAccessibleDescription(description)
            button.setCursor(Qt.CursorShape.PointingHandCursor)
            row = self._row(button, key, title, description)
            arrow = QLabel("›")
            arrow.setStyleSheet(f"font-size: {SECTION_PX}px;")
            row.addWidget(arrow)
            for child in button.findChildren(QWidget):
                child.setAttribute(Qt.WidgetAttribute.WA_TransparentForMouseEvents)
            rows.addWidget(button)
            self.commands[key] = button
        return card

    def _row(self, widget, key, title, description):
        row = QHBoxLayout(widget)
        row.setContentsMargins(SPACE_LG, SPACE_SM, SPACE_LG, SPACE_SM)
        row.setSpacing(SPACE_LG)
        widget.setMinimumHeight(52)
        icon = QLabel()
        icon.setFixedWidth(42)
        icon.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.icons[key] = icon
        row.addWidget(icon)
        divider = QFrame()
        divider.setObjectName("section_line")
        divider.setFixedSize(1, 30)
        row.addWidget(divider)
        labels = QVBoxLayout()
        labels.setSpacing(SPACE_XS)
        heading = QLabel(title)
        heading.setStyleSheet(f"font-size: {SECTION_PX}px; font-weight: 600;")
        labels.addWidget(heading)
        hint = QLabel(description)
        hint.setProperty("sectionHint", True)
        hint.setWordWrap(True)
        labels.addWidget(hint)
        row.addLayout(labels, 1)
        return row
