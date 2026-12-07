"""Элементы рабочей области и очереди файлов."""

from PySide6.QtCore import (
    QEasingCurve,
    QEvent,
    QObject,
    QPropertyAnimation,
    QRectF,
    Qt,
    Signal,
)
from PySide6.QtGui import QIcon, QPainter, QPainterPath, QPalette, QPen
from PySide6.QtWidgets import (
    QAbstractItemView,
    QFrame,
    QHBoxLayout,
    QLabel,
    QPushButton,
    QSizePolicy,
    QStatusBar,
    QStyle,
    QStyleOptionButton,
    QStylePainter,
    QVBoxLayout,
    QWidget,
)

from app.ui.theme.control_styles import FILE_INFO_LABEL_STYLE, MARGINS_NONE, SPACE_LG, SPACE_MD, SPACE_SM, SPACE_XS
from app.ui.theme.icons import UI_ICON_SIZE, apply_button_icon, ui_icon
from app.ui.theme.palette import standard_palette
from app.ui.theme.workspace_styles import (
    build_drop_action_tile_style,
    build_drop_action_tile_text_style,
    build_drop_zone_hint_style,
    build_drop_zone_overlay_style,
)
from app.ui.widgets.buttons import IconButton, setup_standard_primary_button, setup_standard_secondary_button
from app.ui.widgets.formatting import format_file_size

FILE_SCROLL_BUTTON_SIZE = 40


class _FileScrollButton(QPushButton):
    def paintEvent(self, event):
        option = QStyleOptionButton()
        self.initStyleOption(option)
        option.text = ""
        painter = QStylePainter(self)
        painter.drawControl(QStyle.ControlElement.CE_PushButton, option)
        painter.setRenderHint(QPainter.RenderHint.Antialiasing)
        painter.translate(QRectF(self.rect()).center())
        if self.text() == "↓":
            painter.rotate(180)
        pen = QPen(option.palette.buttonText().color(), 1.5, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap)
        pen.setJoinStyle(Qt.PenJoinStyle.RoundJoin)
        painter.setPen(pen)
        arrow = QPainterPath()
        arrow.moveTo(-4, -2)
        arrow.lineTo(0, -6)
        arrow.lineTo(4, -2)
        arrow.moveTo(0, -6)
        arrow.lineTo(0, 6)
        painter.drawPath(arrow)


class FileScrollButtons(QObject):
    """Показывает стрелки у верхнего и нижнего краёв списка."""

    def __init__(self, view: QAbstractItemView) -> None:
        super().__init__(view)
        view.setVerticalScrollMode(QAbstractItemView.ScrollMode.ScrollPerPixel)
        self._viewport = view.viewport()
        self._scrollbar = view.verticalScrollBar()
        self._scroll_animation = QPropertyAnimation(self._scrollbar, b"value", self)
        self._scroll_animation.setDuration(550)
        self._scroll_animation.setEasingCurve(QEasingCurve.Type.InOutCubic)
        self.top_button = _FileScrollButton("↑", view)
        self.bottom_button = _FileScrollButton("↓", view)
        for button, label, limit in (
            (self.top_button, "К началу списка файлов", self._scrollbar.minimum),
            (self.bottom_button, "К концу списка файлов", self._scrollbar.maximum),
        ):
            button.setAccessibleName(label)
            button.setToolTip(label)
            button.setProperty("fileScrollButton", True)
            setup_standard_secondary_button(button, expand=False)
            button.setFixedSize(FILE_SCROLL_BUTTON_SIZE, FILE_SCROLL_BUTTON_SIZE)
            button.clicked.connect(lambda _checked=False, target=limit: self._scroll_to(target()))
            button.raise_()
        self._viewport.installEventFilter(self)
        self._scrollbar.rangeChanged.connect(self._scroll_animation.stop)
        self._scrollbar.rangeChanged.connect(self._sync)
        self._scrollbar.sliderPressed.connect(self._scroll_animation.stop)
        self._scrollbar.actionTriggered.connect(self._scroll_animation.stop)
        self._scrollbar.valueChanged.connect(self._sync_visibility)
        self._sync()

    def eventFilter(self, watched, event):
        if event.type() in (QEvent.Type.Resize, QEvent.Type.Move, QEvent.Type.Show):
            self._sync()
        elif event.type() in (QEvent.Type.Wheel, QEvent.Type.MouseButtonPress, QEvent.Type.Hide):
            self._scroll_animation.stop()
        return super().eventFilter(watched, event)

    def _scroll_to(self, target: int) -> None:
        animation = self._scroll_animation
        animation.stop()
        animation.setStartValue(self._scrollbar.value())
        animation.setEndValue(target)
        animation.start()

    def _sync(self) -> None:
        rect = self._viewport.geometry()
        right = rect.x() + rect.width() - SPACE_LG
        self.top_button.move(right - self.top_button.width(), rect.y() + SPACE_LG)
        self.bottom_button.move(
            right - self.bottom_button.width(),
            rect.y() + rect.height() - self.bottom_button.height() - SPACE_LG,
        )
        self._sync_visibility()

    def _sync_visibility(self) -> None:
        value = self._scrollbar.value()
        can_scroll_up = value > self._scrollbar.minimum()
        can_scroll_down = value < self._scrollbar.maximum()
        transfer_up = self.bottom_button.hasFocus() and not can_scroll_down and can_scroll_up
        transfer_down = self.top_button.hasFocus() and not can_scroll_up and can_scroll_down
        if transfer_up:
            self.top_button.show()
            self.top_button.setFocus()
        elif transfer_down:
            self.bottom_button.show()
            self.bottom_button.setFocus()
        self.top_button.setVisible(can_scroll_up)
        self.bottom_button.setVisible(can_scroll_down)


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

    def __init__(self, parent: QWidget | None = None):
        super().__init__(parent)
        self._warning_text: str | None = None
        self.messageChanged.connect(self._hide_expired_warning)

    def showMessage(self, text: str, timeout: int = 0):
        super().showMessage(text, timeout)
        if text:
            self.messageLogged.emit(text)

    def show_warning(self, text: str) -> None:
        self._warning_text = text
        super().showMessage(text, 6000)
        self.show()

    def _hide_expired_warning(self, message: str) -> None:
        if self._warning_text is not None and message != self._warning_text:
            self._warning_text = None
            self.hide()


class FileDropZone(QWidget):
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
        drop_zone_layout.setSpacing(SPACE_MD)
        drop_zone_layout.addStretch()
        self.drop_document = QLabel()
        self.drop_document.setObjectName("empty_queue_icon")
        self.drop_document.setFixedSize(52, 42)
        self.drop_document.setAlignment(Qt.AlignmentFlag.AlignCenter)
        drop_zone_layout.addWidget(self.drop_document, 0, Qt.AlignmentFlag.AlignHCenter)
        self.drop_zone_hint_label = QLabel("Перетащите файлы или папки сюда")
        self.drop_zone_hint_label.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.drop_zone_hint_label.setWordWrap(True)
        drop_zone_layout.addWidget(self.drop_zone_hint_label)
        self.drop_zone_description = QLabel("Можно также выбрать файлы или папку.")
        self.drop_zone_description.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.drop_zone_description.setWordWrap(True)
        drop_zone_layout.addWidget(self.drop_zone_description)
        drop_buttons_row = QHBoxLayout()
        self.drop_buttons_layout = drop_buttons_row
        drop_buttons_row.setSpacing(SPACE_MD)
        drop_buttons_row.addStretch()
        self.btn_add_files = IconButton("Добавить файлы")
        setup_standard_primary_button(self.btn_add_files, expand=False)
        self.btn_add_files.clicked.connect(self.add_files_requested.emit)
        self.btn_add_folder = IconButton("Добавить папку")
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
        self.drop_document.setPixmap(ui_icon("files-and-folders", f"{mode}-accent").pixmap(28, 28))

    def _fit_button_labels(self):
        """Подгоняет кнопки после загрузки иконок, по реальной области Qt."""
        for button in (self.btn_add_files, self.btn_add_folder):
            button.ensurePolished()
            icon_width = button.icon().actualSize(button.iconSize()).width()
            # Учитываем интервал между иконкой и подписью и оставляем запас по краям.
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
        card.setHeight(min(card.height(), 168))
        card.moveCenter(field_rect.center())
        self.setGeometry(card)
        self.drop_document.setVisible(empty_queue and card.height() >= 122)
        self.drop_zone_description.setVisible(empty_queue and card.height() >= 148)
        self.btn_add_files.setVisible(empty_queue)
        self.btn_add_folder.setVisible(empty_queue)
        self.btn_reset_queue_filters.setVisible(not empty_queue and not unsupported)
        self.btn_show_all_queue_files.setVisible(unsupported)
        self.drop_zone_hint_label.setText(message)
        self.show()
        self.raise_()


class FileQueueSummary(QFrame):
    locate_rename_issue_requested = Signal()

    def __init__(self) -> None:
        super().__init__()
        self._theme_mode = "dark"
        self.setObjectName("file_info_panel")
        summary_layout = QVBoxLayout(self)
        summary_layout.setContentsMargins(0, 0, 0, 0)
        summary_layout.setSpacing(SPACE_MD)
        info_layout = QHBoxLayout()
        info_layout.setContentsMargins(*MARGINS_NONE)
        info_layout.setSpacing(SPACE_SM)

        self.label_batch = self._setup_info_label(QLabel("В работу: 0 файлов"))
        info_layout.addWidget(self.label_batch)
        self.label_count = self._setup_info_label(QLabel("Файлов: 0"))
        info_layout.addWidget(self.label_count)

        self.label_item_size = self._setup_info_label(QLabel("Отмечено: 0"))
        info_layout.addWidget(self.label_item_size)

        info_layout.addStretch()

        self.hidden_marks = QLabel()
        self.hidden_marks.setObjectName("queue_hidden_marks")
        self.hidden_marks.hide()
        info_layout.addWidget(self.hidden_marks)

        self.rename_status_group = QWidget()
        status = QHBoxLayout(self.rename_status_group)
        status.setContentsMargins(*MARGINS_NONE)
        status.setSpacing(SPACE_SM)
        self.rename_validation_label = self._setup_info_label(QLabel("Нет файлов"))
        status.addWidget(self.rename_validation_label)
        self.btn_locate_rename_issue = IconButton("К проблеме")
        setup_standard_secondary_button(self.btn_locate_rename_issue, expand=False)
        self.btn_locate_rename_issue.setToolTip("Показать первую проблему с именем")
        self.btn_locate_rename_issue.clicked.connect(self.locate_rename_issue_requested.emit)
        self.btn_locate_rename_issue.hide()
        status.addWidget(self.btn_locate_rename_issue)
        info_layout.addWidget(self.rename_status_group)
        self.ready_label = self._setup_info_label(QLabel())
        self.ready_label.setObjectName("queue_ready")
        info_layout.addWidget(self.ready_label)
        summary_layout.addLayout(info_layout)

    def set_counts(
        self,
        total_files: int,
        visible: int,
        checked_count: int,
        checked_size: int,
        total_size: int,
    ) -> None:
        self.label_count.setText(
            f"Файлов: {total_files}" if visible == total_files else f"Видно: {visible} из {total_files}"
        )
        self.label_count.setVisible(visible != total_files)
        self.label_item_size.setText(
            f"Отмечено: {checked_count} · {format_file_size(checked_size)}" if checked_count else "Отмечено: 0"
        )
        self.label_item_size.setVisible(bool(checked_count))
        self.label_batch.setToolTip(
            "\n".join((self.label_count.text(), self.label_item_size.text(), f"Всего: {format_file_size(total_size)}"))
        )

    def set_batch(self, count_text: str, size: int, hidden_marks: int) -> None:
        size_text = f" · {format_file_size(size)}" if size else ""
        self.label_batch.setText(f"В работу: {count_text}{size_text}")
        self.hidden_marks.setText(f"Скрыто отмеченных: {hidden_marks}")
        self.hidden_marks.setVisible(bool(hidden_marks))

    def set_readiness(self, text: str, *, ready: bool) -> None:
        colors = standard_palette(self._theme_mode)
        self.ready_label.setStyleSheet(f"color: {colors['success_fg' if ready else 'warning_fg']};")
        self.ready_label.setText(text)
        self.ready_label.setVisible(bool(text))

    def set_rename_ready(self, *, visible: bool, ready: bool) -> None:
        colors = standard_palette(self._theme_mode)
        tone = colors["success_fg" if ready else "placeholder"]
        self.rename_validation_label.setStyleSheet(f"{FILE_INFO_LABEL_STYLE} color: {tone};")
        self.rename_status_group.setVisible(visible)

    def apply_theme(self, mode: str) -> None:
        self._theme_mode = mode
        self.btn_locate_rename_issue.setProperty("buttonIconName", "locate-issue")
        apply_button_icon(self.btn_locate_rename_issue, mode)
        self.hidden_marks.setStyleSheet(f"color: {standard_palette(mode)['warning_fg']};")

    @staticmethod
    def _setup_info_label(label: QLabel) -> QLabel:
        label.setFixedHeight(18)
        label.setStyleSheet(FILE_INFO_LABEL_STYLE)
        return label
