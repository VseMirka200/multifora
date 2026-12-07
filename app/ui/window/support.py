"""Карточки раздела «Справка»."""

from PySide6.QtCore import Qt
from PySide6.QtWidgets import (
    QFrame,
    QHBoxLayout,
    QLabel,
    QPushButton,
    QScrollArea,
    QVBoxLayout,
    QWidget,
)

from app.ui.theme.control_styles import PAGE_SECTION_SPACING, SPACE_MD, SPACE_XS


class SupportPage(QScrollArea):
    """Показывает команды справки и результат ручной проверки обновлений."""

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
        self.update_feedback = QLabel()
        self.update_feedback.setObjectName("settings_feedback")
        self.update_feedback.setTextFormat(Qt.TextFormat.PlainText)
        self.update_feedback.setWordWrap(True)
        self.update_feedback.hide()

        for key, title, description in (
            ("guide", "Руководство", "Настройка операций и обработка файлов."),
            ("updates", "Проверить обновления", "Посмотреть, доступна ли новая версия."),
            ("save", "Журнал операций", "Посмотреть ход операций и сообщения об ошибках."),
            ("feedback", "Обратная связь", "Сообщить об ошибке, задать вопрос или предложить улучшение."),
            ("help", "О программе", "Версия и сведения о проекте."),
        ):
            layout.addWidget(self._create_card(key, title, description))
            if key == "updates":
                layout.addWidget(self.update_feedback)
        layout.addStretch()

    def show_update_feedback(self, message: str) -> None:
        """Обновляет сообщение под карточкой, даже если пользователь открыл другую вкладку."""
        self.update_feedback.setText(message)
        self.update_feedback.show()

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
