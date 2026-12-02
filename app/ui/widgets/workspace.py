"""Зона добавления файлов, сводка очереди и строка состояния."""

from PySide6.QtCore import (
    QRectF,
    Qt,
    Signal,
)
from PySide6.QtGui import (
    QIcon,
    QPainter,
    QPalette,
    QPen,
)
from PySide6.QtWidgets import (
    QFrame,
    QHBoxLayout,
    QLabel,
    QSizePolicy,
    QStatusBar,
    QStyle,
    QStyleOptionButton,
    QVBoxLayout,
    QWidget,
)

from app.ui.ui_icons import UI_ICON_SIZE, apply_button_icon, ui_icon
from app.ui.ui_styles import (
    FILE_INFO_LABEL_STYLE,
    MARGINS_NONE,
    SPACE_LG,
    SPACE_MD,
    SPACE_SM,
    SPACE_XS,
    build_drop_action_tile_style,
    build_drop_action_tile_text_style,
    build_drop_zone_hint_style,
    build_drop_zone_overlay_style,
    build_file_info_separator_style,
)
from app.ui.widgets.buttons import IconButton, setup_standard_primary_button, setup_standard_secondary_button


class DropZoneOverlay(QWidget):
    def paintEvent(self, event):
        super().paintEvent(event)
        painter = QPainter(self)
        painter.setRenderHint(QPainter.RenderHint.Antialiasing)
        pen = QPen(self.palette().color(QPalette.ColorRole.WindowText))
        pen.setWidthF(1.25)
        pen.setDashPattern([4, 3])
        painter.setPen(pen)
        painter.setBrush(Qt.BrushStyle.NoBrush)
        painter.drawRoundedRect(QRectF(self.rect()).adjusted(1, 1, -1, -1), 12, 12)


class DropActionTile(QFrame):
    clicked = Signal()

    def __init__(self, icon: QIcon, text: str, parent=None):
        super().__init__(parent)
        self.setObjectName("drop_action_tile")
        self.setCursor(Qt.CursorShape.PointingHandCursor)
        self.setFixedSize(144, 132)
        self._theme = "dark"

        layout = QVBoxLayout(self)
        layout.setContentsMargins(SPACE_XS, SPACE_XS, SPACE_XS, SPACE_XS)
        layout.setSpacing(SPACE_MD)
        layout.setAlignment(Qt.AlignmentFlag.AlignCenter)

        if not icon.isNull():
            icon_label = QLabel()
            icon_label.setAlignment(Qt.AlignmentFlag.AlignCenter)
            icon_label.setPixmap(icon.pixmap(UI_ICON_SIZE))
            icon_label.setAttribute(Qt.WidgetAttribute.WA_TransparentForMouseEvents, True)
            layout.addWidget(icon_label, 0, Qt.AlignmentFlag.AlignHCenter)

        self.text_label = QLabel(text)
        self.text_label.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.text_label.setAttribute(Qt.WidgetAttribute.WA_TransparentForMouseEvents, True)
        layout.addWidget(self.text_label, 0, Qt.AlignmentFlag.AlignHCenter)
        self._apply_theme_style()

    def mouseReleaseEvent(self, event):
        if event.button() == Qt.MouseButton.LeftButton:
            self.clicked.emit()
            event.accept()
            return
        super().mouseReleaseEvent(event)

    def set_theme_mode(self, mode: str):
        self._theme = "light" if str(mode).lower() == "light" else "dark"
        self._apply_theme_style()

    def _apply_theme_style(self):
        self.setStyleSheet(build_drop_action_tile_style(self._theme))
        if hasattr(self, "text_label"):
            self.text_label.setStyleSheet(build_drop_action_tile_text_style(self._theme))


class LoggingStatusBar(QStatusBar):
    messageLogged = Signal(str)

    def showMessage(self, text: str, timeout: int = 0):
        super().showMessage(text, timeout)
        if text:
            self.messageLogged.emit(text)


class FileDropZone(DropZoneOverlay):
    add_files_requested = Signal()
    add_folder_requested = Signal()
    reset_filters_requested = Signal()
    show_queue_requested = Signal()

    def __init__(self, parent: QWidget) -> None:
        super().__init__(parent)
        self.setObjectName("drop_zone_overlay")
        self.setAcceptDrops(True)
        self.setStyleSheet(build_drop_zone_overlay_style("dark"))
        drop_zone_layout = QVBoxLayout(self)
        drop_zone_layout.setContentsMargins(SPACE_LG, SPACE_MD, SPACE_LG, SPACE_MD)
        drop_zone_layout.setSpacing(SPACE_LG)
        drop_zone_layout.addStretch()
        self.drop_document = QLabel()
        self.drop_document.setAlignment(Qt.AlignmentFlag.AlignCenter)
        drop_zone_layout.addWidget(self.drop_document)
        self.drop_zone_hint_label = QLabel("Перетащите файлы или папки сюда")
        self.drop_zone_hint_label.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.drop_zone_hint_label.setWordWrap(True)
        drop_zone_layout.addWidget(self.drop_zone_hint_label)
        drop_buttons_row = QHBoxLayout()
        self.drop_buttons_layout = drop_buttons_row
        drop_buttons_row.setSpacing(SPACE_LG)
        drop_buttons_row.addStretch()
        self.btn_add_files = IconButton("Добавить файлы")
        setup_standard_primary_button(self.btn_add_files, expand=False)
        self.btn_add_files.clicked.connect(self.add_files_requested.emit)
        self.btn_add_folder = IconButton("Добавить папки")
        setup_standard_secondary_button(self.btn_add_folder, expand=False)
        self.btn_add_folder.clicked.connect(self.add_folder_requested.emit)
        for button in (self.btn_add_files, self.btn_add_folder):
            # Иконки присваиваются позже через apply_window_icons(). Пока
            # не фиксируем ширину: иначе текст измерится без иконки и обрежется.
            button.setSizePolicy(QSizePolicy.Policy.Fixed, QSizePolicy.Policy.Fixed)
            drop_buttons_row.addWidget(button)
        drop_buttons_row.addStretch()
        drop_zone_layout.addLayout(drop_buttons_row)
        self.btn_reset_queue_filters = IconButton("Сбросить фильтры")
        setup_standard_secondary_button(self.btn_reset_queue_filters)
        self.btn_reset_queue_filters.clicked.connect(self.reset_filters_requested.emit)
        drop_zone_layout.addWidget(self.btn_reset_queue_filters)
        self.btn_show_all_queue_files = IconButton("Показать общую очередь")
        setup_standard_secondary_button(self.btn_show_all_queue_files)
        self.btn_show_all_queue_files.clicked.connect(self.show_queue_requested.emit)
        drop_zone_layout.addWidget(self.btn_show_all_queue_files)
        drop_zone_layout.addStretch()

    def apply_theme(self, mode: str) -> None:
        for button, icon in (
            (self.btn_add_files, "add-file"),
            (self.btn_add_folder, "add-folder"),
            (self.btn_reset_queue_filters, "reset-filters"),
            (self.btn_show_all_queue_files, "queue"),
        ):
            button.setProperty("buttonIconName", icon)
            apply_button_icon(button, mode)
        self._fit_button_labels()
        self.setStyleSheet(build_drop_zone_overlay_style(mode))
        self.drop_zone_hint_label.setStyleSheet(build_drop_zone_hint_style(mode))
        self.drop_document.setPixmap(ui_icon("document", mode).pixmap(36, 36))

    def _fit_button_labels(self):
        """Подгоняет кнопки после загрузки иконок, по реальной области Qt."""
        for button in (self.btn_add_files, self.btn_add_folder):
            button.ensurePolished()
            icon_width = button.icon().actualSize(button.iconSize()).width()
            # draw_icon_caption() использует интервал 5px и рисует глифы
            # через QPainterPath. Небольшой запас учитывает края глифов.
            needed = button.fontMetrics().horizontalAdvance(button.text()) + 5
            if icon_width:
                needed += icon_width + 5
            width = max(1, button.sizeHint().width())
            for _ in range(40):
                option = QStyleOptionButton()
                button.initStyleOption(option)
                option.rect.setWidth(width)
                content_rect = button.style().subElementRect(QStyle.SubElement.SE_PushButtonContents, option, button)
                if content_rect.width() >= needed:
                    break
                width += max(4, needed - content_rect.width())
            button.setFixedWidth(width)

    def show_on(self, surface: QWidget, message: str, *, empty_queue: bool, unsupported: bool) -> None:
        field_rect = surface.rect()
        field_rect.moveTopLeft(surface.mapTo(self.parentWidget(), field_rect.topLeft()))
        card = field_rect.adjusted(8, 6, -8, -6)
        margins = self.layout().contentsMargins()
        buttons_width = (
            self.btn_add_files.sizeHint().width()
            + self.btn_add_folder.sizeHint().width()
            + self.drop_buttons_layout.spacing()
            + margins.left()
            + margins.right()
        )
        card.setWidth(min(card.width(), max(420, buttons_width)))
        self.drop_buttons_layout.setDirection(
            QHBoxLayout.Direction.TopToBottom if card.width() < buttons_width else QHBoxLayout.Direction.LeftToRight
        )
        card.setHeight(min(card.height(), 150))
        card.moveCenter(field_rect.center())
        self.setGeometry(card)
        self.drop_document.setVisible(empty_queue and card.height() >= 125)
        self.btn_add_files.setVisible(empty_queue)
        self.btn_add_folder.setVisible(empty_queue)
        self.btn_reset_queue_filters.setVisible(not empty_queue and not unsupported)
        self.btn_show_all_queue_files.setVisible(unsupported)
        self.drop_zone_hint_label.setText(message)
        self.show()
        self.raise_()


class FileQueueSummary(QFrame):
    locate_rename_issue_requested = Signal()
    reset_filters_requested = Signal()

    def __init__(self) -> None:
        super().__init__()
        self.setObjectName("file_info_panel")
        summary_layout = QVBoxLayout(self)
        summary_layout.setContentsMargins(0, 0, 0, 0)
        summary_layout.setSpacing(SPACE_MD)
        info_layout = QHBoxLayout()
        info_layout.setContentsMargins(*MARGINS_NONE)
        info_layout.setSpacing(SPACE_SM)

        self.label_count = self._setup_info_label(QLabel("Файлов: 0"))
        info_layout.addWidget(self.label_count)

        count_size_separator = self._create_info_separator()
        info_layout.addWidget(count_size_separator)

        self.label_item_size = self._setup_info_label(QLabel("Отмечено: 0"))
        info_layout.addWidget(self.label_item_size)

        size_total_separator = self._create_info_separator()
        info_layout.addWidget(size_total_separator)
        self._file_info_separators = [
            count_size_separator,
            size_total_separator,
        ]

        self.label_total_size = self._setup_info_label(QLabel("Всего: 0 МБ"))
        info_layout.addWidget(self.label_total_size)

        self.rename_status_group = QWidget()
        status = QHBoxLayout(self.rename_status_group)
        status.setContentsMargins(*MARGINS_NONE)
        status.setSpacing(SPACE_SM)
        separator = self._create_info_separator()
        self._file_info_separators.append(separator)
        status.addWidget(separator)
        self.rename_validation_label = self._setup_info_label(QLabel("Нет файлов"))
        status.addWidget(self.rename_validation_label)
        self.btn_locate_rename_issue = IconButton("К проблеме")
        setup_standard_secondary_button(self.btn_locate_rename_issue, expand=False)
        self.btn_locate_rename_issue.setToolTip("Показать первую проблему с именем")
        self.btn_locate_rename_issue.clicked.connect(self.locate_rename_issue_requested.emit)
        self.btn_locate_rename_issue.hide()
        status.addWidget(self.btn_locate_rename_issue)
        info_layout.addWidget(self.rename_status_group)
        info_layout.addStretch()
        self.btn_clear_active_filters = IconButton("Сбросить фильтры")
        setup_standard_secondary_button(self.btn_clear_active_filters, expand=False)
        self.btn_clear_active_filters.clicked.connect(self.reset_filters_requested.emit)
        self.btn_clear_active_filters.hide()
        info_layout.addWidget(self.btn_clear_active_filters)
        summary_layout.addLayout(info_layout)

    def set_counts(
        self,
        total_files: int,
        visible: int,
        checked_count: int,
        checked_size: float,
        total_size: float,
    ) -> None:
        self.label_count.setText(
            f"Файлов: {total_files}" if visible == total_files else f"Видно: {visible} из {total_files}"
        )
        self.label_item_size.setText(
            f"Отмечено: {checked_count} · {checked_size:.2f} МБ" if checked_count else "Отмечено: 0"
        )
        self.label_total_size.setVisible(bool(total_files))
        self._file_info_separators[-1].setVisible(bool(total_files))
        self.label_total_size.setText(f"Всего: {total_size:.2f} МБ")

    def apply_theme(self, mode: str) -> None:
        for separator in self._file_info_separators:
            separator.setStyleSheet(build_file_info_separator_style(mode))
        for button, icon in (
            (self.btn_locate_rename_issue, "locate-issue"),
            (self.btn_clear_active_filters, "reset-filters"),
        ):
            button.setProperty("buttonIconName", icon)
            apply_button_icon(button, mode)

    @staticmethod
    def _setup_info_label(label: QLabel) -> QLabel:
        label.setFixedHeight(18)
        label.setStyleSheet(FILE_INFO_LABEL_STYLE)
        return label

    @staticmethod
    def _create_info_separator() -> QFrame:
        separator = QFrame()
        separator.setFrameShape(QFrame.Shape.VLine)
        separator.setFrameShadow(QFrame.Shadow.Plain)
        separator.setObjectName("file_info_separator")
        separator.setStyleSheet(build_file_info_separator_style("dark"))
        separator.setFixedWidth(1)
        separator.setFixedHeight(16)
        return separator
