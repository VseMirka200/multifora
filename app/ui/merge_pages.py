"""Миниатюры страниц перед объединением документов."""

from pathlib import Path

from PySide6.QtCore import (
    QByteArray,
    QEasingCurve,
    QItemSelectionModel,
    QMimeData,
    QRect,
    QSize,
    Qt,
    QThread,
    QVariantAnimation,
    Signal,
)
from PySide6.QtGui import QColor, QDrag, QFont, QIcon, QImage, QPainter, QPixmap
from PySide6.QtWidgets import (
    QDialog,
    QFrame,
    QHBoxLayout,
    QLabel,
    QListWidget,
    QListWidgetItem,
    QPushButton,
    QStyle,
    QStyledItemDelegate,
    QVBoxLayout,
    QWidget,
)

from app.domain.craft_routes import MERGE_EXTENSIONS
from app.domain.merge import plan_merge
from app.domain.operation_requests import FileStamp
from app.infrastructure.filesystem import file_stamp
from app.integrations.craft_bridge import bridge
from app.ui.palette import standard_palette
from app.ui.qt_utils import signals_blocked
from app.ui.typography import CAPTION_PX, SEMIBOLD_WEIGHT
from app.ui.ui_icons import apply_button_icon, button_icon, ui_icon
from app.ui.ui_styles import MARGINS_NONE, PAGE_CONTENT_MARGINS, PAGE_SECTION_SPACING, SPACE_SM
from app.ui.widgets.buttons import IconButton, setup_standard_primary_button, setup_standard_secondary_button
from app.ui.widgets.dialogs import setup_standard_dialog
from app.ui.widgets.theme import resolve_widget_theme_mode


class _PreviewCancelled(Exception):
    pass


class ThumbnailLoader(QThread):
    thumbnail = Signal(int, int, QImage)
    failed = Signal(str)

    def __init__(self, paths, parent):
        super().__init__(parent)
        self.paths = paths

    def _checkpoint(self) -> None:
        if self.isInterruptionRequested():
            raise _PreviewCancelled

    def run(self):
        import tempfile

        try:
            with tempfile.TemporaryDirectory(prefix="multifora-preview-") as temp:
                for source, path in enumerate(self.paths):
                    self._checkpoint()
                    if Path(path).suffix.lower() == ".docx":
                        pdf = str(Path(temp) / f"source-{source}.pdf")
                        bridge.call("wordcraft", "convert", input=path, output=pdf, checkpoint=self._checkpoint)
                    else:
                        pdf = path
                    count = bridge.call("pdfcraft", "page_count", input=pdf, checkpoint=self._checkpoint)["pages"]
                    for page in range(count):
                        png = str(Path(temp) / f"preview-{source}-{page}.png")
                        bridge.call(
                            "pdfcraft",
                            "render",
                            input=pdf,
                            output=png,
                            page=page,
                            dpi=36,
                            checkpoint=self._checkpoint,
                        )
                        image = QImage(png)
                        if image.isNull():
                            raise RuntimeError("Невозможно прочитать миниатюру")
                        thumbnail = image.scaled(
                            140, 140, Qt.AspectRatioMode.KeepAspectRatio, Qt.TransformationMode.SmoothTransformation
                        )
                        self.thumbnail.emit(source, page, thumbnail)
                        Path(png).unlink()
        except _PreviewCancelled:
            return
        except Exception as exc:
            self.failed.emit(str(exc))


class PageCardDelegate(QStyledItemDelegate):
    def sizeHint(self, option, index):
        return QSize(148, 186)

    def paint(self, painter, option, index):
        mode = resolve_widget_theme_mode(option.widget)
        colors = standard_palette(mode)
        selected = bool(option.state & QStyle.StateFlag.State_Selected)
        focused = bool(option.state & QStyle.StateFlag.State_HasFocus)
        card = option.rect.adjusted(1, 1, -2, -2)
        painter.save()
        painter.setRenderHint(QPainter.RenderHint.Antialiasing)
        painter.setPen(QColor(colors["accent" if selected or focused else "border"]))
        painter.setBrush(QColor(colors["inactive_accent" if selected else "bg"]))
        painter.drawRoundedRect(card, 6, 6)

        badge = QRect(card.left() + 8, card.top() + 8, 24, 22)
        painter.setPen(Qt.PenStyle.NoPen)
        painter.setBrush(QColor(colors["accent" if selected else "raised"]))
        painter.drawRoundedRect(badge, 4, 4)
        painter.setPen(QColor(colors["on_accent" if selected else "fg"]))
        caption_font = QFont(option.font)
        caption_font.setPixelSize(CAPTION_PX)
        badge_font = QFont(caption_font)
        badge_font.setWeight(QFont.Weight(SEMIBOLD_WEIGHT))
        painter.setFont(badge_font)
        painter.drawText(badge, Qt.AlignmentFlag.AlignCenter, str(index.row() + 1))
        grip = button_icon("grip", mode, "secondary")
        grip.paint(painter, QRect(card.right() - 24, card.top() + 10, 16, 16))

        icon = index.data(Qt.ItemDataRole.DecorationRole)
        image_rect = QRect(card.left() + 8, card.top() + 34, card.width() - 16, 104)
        if isinstance(icon, QIcon):
            icon.paint(painter, image_rect)
        title, _, subtitle = (index.data() or "").partition("\n")
        name = title.partition(". ")[2] or title
        text_rect = QRect(image_rect.left(), image_rect.bottom() + 6, image_rect.width(), 19)
        painter.setFont(option.font)
        painter.setPen(QColor(colors["accent" if selected else "fg"]))
        name = painter.fontMetrics().elidedText(name, Qt.TextElideMode.ElideRight, text_rect.width())
        painter.drawText(text_rect, Qt.AlignmentFlag.AlignVCenter, name)
        painter.setFont(caption_font)
        painter.setPen(QColor(colors["placeholder"]))
        painter.drawText(text_rect.translated(0, 17), Qt.AlignmentFlag.AlignVCenter, subtitle)
        painter.restore()


class PageList(QListWidget):
    """Список страниц, которые можно переставлять перетаскиванием в сетке."""

    order_changed = Signal()
    _PAGE_MIME = "application/x-multifora-page-index"

    def __init__(self, parent):
        super().__init__(parent)
        self.setViewMode(QListWidget.ViewMode.IconMode)
        self.setResizeMode(QListWidget.ResizeMode.Adjust)
        self.setFlow(QListWidget.Flow.LeftToRight)
        self.setWrapping(True)
        self.setMovement(QListWidget.Movement.Snap)
        self.setSelectionMode(QListWidget.SelectionMode.ExtendedSelection)
        self.setDragEnabled(True)
        self.setAcceptDrops(True)
        self.viewport().setAcceptDrops(True)
        self.setDropIndicatorShown(True)
        self.setDragDropMode(QListWidget.DragDropMode.DragDrop)
        self.setDefaultDropAction(Qt.DropAction.MoveAction)
        self.setDragDropOverwriteMode(False)
        self.setIconSize(QSize(140, 140))
        self.setGridSize(QSize(154, 192))
        self.setItemDelegate(PageCardDelegate(self))
        self._move_animation = None

    def clear(self):
        if self._move_animation is not None:
            self._move_animation.stop()
            self._move_animation.deleteLater()
            self._move_animation = None
        super().clear()

    def move_current(self, row):
        current = self.currentRow()
        if current < 0 or not 0 <= row < self.count() or row == current:
            return
        self._move_page(current, row)

    def _move_page(self, source, destination):
        if self._move_animation is not None:
            self._move_animation.stop()
            self._move_animation.deleteLater()
            self._move_animation = None
            self.doItemsLayout()
        pages = [self.item(i) for i in range(self.count())]
        positions = {id(page): self.visualItemRect(page).topLeft() for page in pages}
        selected = [page for page in pages if page.isSelected()]
        item = self.takeItem(source)
        self.insertItem(destination, item)
        self.setCurrentItem(item, QItemSelectionModel.SelectionFlag.NoUpdate)
        for page in selected:
            page.setSelected(True)
        self.doItemsLayout()
        self.order_changed.emit()
        ends = [(self.item(i), self.visualItemRect(self.item(i)).topLeft()) for i in range(self.count())]
        moves = [(page, positions[id(page)], end) for page, end in ends if positions[id(page)] != end]
        if not moves:
            return
        animation = QVariantAnimation(self)
        animation.setDuration(220)
        animation.setStartValue(0.0)
        animation.setEndValue(1.0)
        animation.setEasingCurve(QEasingCurve.Type.OutCubic)

        def update(value):
            for page, start, end in moves:
                index = self.indexFromItem(page)
                if index.isValid():
                    self.setPositionForIndex(start + (end - start) * value, index)

        def finish():
            self._move_animation = None
            self.doItemsLayout()
            animation.deleteLater()

        animation.valueChanged.connect(update)
        animation.finished.connect(finish)
        self._move_animation = animation
        update(0.0)
        animation.start()

    def startDrag(self, supported_actions):
        row = self.currentRow()
        if row < 0:
            return
        mime = QMimeData()
        mime.setData(self._PAGE_MIME, QByteArray(str(row).encode("ascii")))
        drag = QDrag(self)
        drag.setMimeData(mime)
        item = self.item(row)
        if item is not None and not item.icon().isNull():
            drag.setPixmap(item.icon().pixmap(96, 96))
            drag.setHotSpot(drag.pixmap().rect().center())
        self._drag_item = item
        self._drag_original_row = row
        result = drag.exec(Qt.DropAction.MoveAction)
        if result != Qt.DropAction.MoveAction and self._drag_item is not None:
            current = self.row(self._drag_item)
            if current >= 0 and current != self._drag_original_row:
                self._move_page(current, self._drag_original_row)
        self._drag_item = None

    def dragEnterEvent(self, event):
        if event.mimeData().hasFormat(self._PAGE_MIME):
            event.setDropAction(Qt.DropAction.MoveAction)
            event.accept()
            return
        event.ignore()

    def dragMoveEvent(self, event):
        if event.mimeData().hasFormat(self._PAGE_MIME):
            if event.source() is self and getattr(self, "_drag_item", None) is not None:
                self._preview_drop(event.position().toPoint())
            event.setDropAction(Qt.DropAction.MoveAction)
            event.accept()
            return
        event.ignore()

    def dropEvent(self, event):
        if event.source() is not self or not event.mimeData().hasFormat(self._PAGE_MIME):
            event.ignore()
            return
        if getattr(self, "_drag_item", None) is None:
            event.ignore()
            return
        self._preview_drop(event.position().toPoint())
        event.setDropAction(Qt.DropAction.MoveAction)
        event.accept()

    def _preview_drop(self, pos):
        source_row = self.row(self._drag_item)
        if source_row < 0:
            return

        target_row = self.indexAt(pos).row()
        if target_row < 0:
            # При отпускании в промежутке между элементами выбираем ближайшую
            # ячейку; за последним рядом — конец списка.
            rects = [self.visualItemRect(self.item(i)) for i in range(self.count())]
            if not rects or pos.y() > max(rect.bottom() for rect in rects):
                target_row = self.count() - 1
                insert_after = True
            else:
                target_row = min(
                    range(self.count()),
                    key=lambda i: (self.visualItemRect(self.item(i)).center() - pos).manhattanLength(),
                )
                rect = self.visualItemRect(self.item(target_row))
                insert_after = pos.y() > rect.center().y() or (
                    abs(pos.y() - rect.center().y()) <= rect.height() // 3 and pos.x() > rect.center().x()
                )
        else:
            rect = self.visualItemRect(self.item(target_row))
            # Сетка читается слева направо, затем сверху вниз.
            insert_after = pos.y() > rect.center().y() or (
                abs(pos.y() - rect.center().y()) <= rect.height() // 3 and pos.x() > rect.center().x()
            )

        destination = target_row + (1 if insert_after else 0)
        if destination > source_row:
            destination -= 1
        destination = max(0, min(destination, self.count() - 1))
        if destination != source_row:
            self._move_page(source_row, destination)


class MergePagesPanel(QWidget):
    ready_changed = Signal()
    preview_idle = Signal()
    source_checked = Signal(object, bool)
    queue_requested = Signal()
    page_selection_changed = Signal()
    _reset_message = "Исходные файлы изменились. Проверьте предпросмотр и заново выберите или переставьте страницы."

    def __init__(self, parent=None):
        super().__init__(parent)
        self.files = []
        self._file_signature: tuple[tuple[str, FileStamp | None], ...] = ()
        self._missing_engines: tuple[str, ...] = ()
        self._source_error = ""
        self.page_selection_reset = False
        self.loader = None
        self._preview_pending = False
        self.ready = False
        self.generation = 0
        layout = QHBoxLayout(self)
        layout.setContentsMargins(*MARGINS_NONE)
        layout.setSpacing(PAGE_SECTION_SPACING)
        sidebar = QFrame()
        sidebar.setObjectName("merge_sources")
        sidebar.setMinimumWidth(224)
        sidebar.setMaximumWidth(260)
        source_layout = QVBoxLayout(sidebar)
        source_layout.setContentsMargins(*PAGE_CONTENT_MARGINS)
        source_layout.setSpacing(SPACE_SM)
        source_header = QLabel("Исходные документы")
        source_header.setObjectName("merge_pages_header")
        source_header.setWordWrap(True)
        source_layout.addWidget(source_header)
        self.source_summary = QLabel()
        self.source_summary.setObjectName("page_description")
        source_layout.addWidget(self.source_summary)
        self.sources = QListWidget()
        self.sources.setObjectName("merge_source_list")
        self.sources.setAccessibleName("Исходные документы")
        self.sources.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        self.sources.setTextElideMode(Qt.TextElideMode.ElideRight)
        self.sources.itemChanged.connect(self._on_source_check)
        source_layout.addWidget(self.sources, 1)
        self.queue_button = IconButton("Общая очередь")
        setup_standard_secondary_button(self.queue_button, icon_name="choose-folder")
        self.queue_button.clicked.connect(self.queue_requested.emit)
        source_layout.addWidget(self.queue_button)
        formats_title = QLabel("Формат результата")
        formats_title.setObjectName("page_description")
        source_layout.addWidget(formats_title)
        self.formats = QLabel("—")
        self.formats.setObjectName("merge_formats")
        source_layout.addWidget(self.formats)
        formats_hint = QLabel("DOCX — только целые документы DOCX в исходном порядке.")
        formats_hint.setObjectName("page_description")
        formats_hint.setWordWrap(True)
        source_layout.addWidget(formats_hint)
        layout.addWidget(sidebar, 1)

        self.preview_body = QFrame()
        self.preview_body.setObjectName("merge_preview")
        body = QVBoxLayout(self.preview_body)
        body.setContentsMargins(*PAGE_CONTENT_MARGINS)
        body.setSpacing(SPACE_SM)
        layout.addWidget(self.preview_body, 4)
        header = QLabel("Страницы результата")
        header.setObjectName("merge_pages_header")
        body.addWidget(header)
        self.page_summary = QLabel()
        self.page_summary.setObjectName("page_description")
        body.addWidget(self.page_summary)
        self.preview_area = QWidget()
        self.preview_area.setObjectName("merge_preview_area")
        area = QVBoxLayout(self.preview_area)
        area.setContentsMargins(*MARGINS_NONE)
        area.setSpacing(SPACE_SM)
        body.addWidget(self.preview_area, 1)
        self.hint = QLabel("Добавьте PDF или DOCX для объединения")
        self.hint.setWordWrap(True)
        self.hint.hide()
        area.addWidget(self.hint)
        self.pages = PageList(self)
        self.pages.setObjectName("merge_page_grid")
        self.pages.setToolTip("Выделите несколько страниц с Ctrl или Shift, чтобы объединить только их.")
        area.addWidget(self.pages, 1)
        self.pages.order_changed.connect(self.renumber)
        self.pages.order_changed.connect(self._update_summary)
        self.pages.itemSelectionChanged.connect(self._update_summary)
        self._source_rows = ()
        self._theme_mode = "dark"
        self._update_summary()

    def apply_theme(self, mode) -> None:
        self._theme_mode = mode
        apply_button_icon(self.queue_button, mode)
        icon = ui_icon("document", f"{mode}-accent")
        with signals_blocked(self.sources):
            for index in range(self.sources.count()):
                self.sources.item(index).setIcon(icon)

    def set_source_queue(self, files, is_checked) -> None:
        rows = tuple((file, is_checked(file)) for file in files)
        if rows == self._source_rows:
            return
        same_files = [file for file, _checked in rows] == [file for file, _checked in self._source_rows]
        self._source_rows = rows
        if same_files:
            with signals_blocked(self.sources):
                for index, (_file, checked) in enumerate(rows):
                    self.sources.item(index).setCheckState(
                        Qt.CheckState.Checked if checked else Qt.CheckState.Unchecked
                    )
            return
        current_row = self.sources.currentRow()
        icon = ui_icon("document", f"{self._theme_mode}-accent")
        with signals_blocked(self.sources):
            self.sources.clear()
            for file, checked in rows:
                item = QListWidgetItem(icon, file.name)
                item.setToolTip(file.path)
                item.setData(Qt.ItemDataRole.UserRole, file)
                item.setCheckState(Qt.CheckState.Checked if checked else Qt.CheckState.Unchecked)
                self.sources.addItem(item)
            self.sources.setCurrentRow(min(current_row, self.sources.count() - 1))

    def _on_source_check(self, item) -> None:
        self.source_checked.emit(item.data(Qt.ItemDataRole.UserRole), item.checkState() == Qt.CheckState.Checked)

    def _update_summary(self) -> None:
        self.source_summary.setText(f"В работу: {len(self.files)}")
        selected = len(self.pages.selectedItems())
        total = self.pages.count()
        if total:
            scope = f"Выбрано {selected} из {total}" if selected >= 2 else f"Все страницы: {total}"
            self.page_summary.setText(f"{scope} · Ctrl / Shift")
        else:
            self.page_summary.clear()
        self.page_summary.setVisible(bool(total))
        plan = plan_merge([file.path for file in self.files], page_order=self.custom_page_order())
        self.formats.setText(" / ".join(plan.output_formats).upper() if plan else "—")
        self.page_selection_changed.emit()

    def stop(self) -> bool:
        self.generation += 1
        self._preview_pending = False
        if self.loader is None:
            return True
        self.loader.requestInterruption()
        return False

    def wait_for_shutdown(self) -> None:
        if not self.stop():
            self.loader.wait()

    @property
    def source_stamps(self) -> tuple[FileStamp, ...]:
        return tuple(stamp for _, stamp in self._file_signature if stamp is not None)

    def merge_block_reason(self) -> str:
        if self._source_error:
            return self._source_error
        if (
            self.page_selection_reset
            and not self._missing_engines
            and (self._preview_pending or self.loader is not None)
        ):
            return "Дождитесь обновления предпросмотра."
        return ""

    def set_files(self, files):
        suffixes = {Path(file.path).suffix.lower() for file in files}
        formats_match = bool(suffixes) and suffixes <= MERGE_EXTENSIONS
        engines = ("pdfcraft", "wordcraft") if ".docx" in suffixes else ("pdfcraft",)
        missing_engines = tuple(engine for engine in engines if formats_match and not bridge.available(engine))
        stamps = []
        unavailable = []
        for file in files:
            try:
                stamp = file_stamp(file.path)
            except OSError:
                stamp = None
                unavailable.append(file.name)
            stamps.append((file.path, stamp))
        files_signature = tuple(stamps)
        if files_signature == self._file_signature and missing_engines == self._missing_engines:
            return

        same_paths = [file.path for file in files] == [path for path, _ in self._file_signature]
        self.page_selection_reset = same_paths and (self.page_selection_reset or bool(self.custom_page_order()))
        self.stop()
        self._file_signature = files_signature
        self._missing_engines = missing_engines
        self.files = list(files)
        self.pages.clear()
        self.ready = False
        self._source_error = ""
        if unavailable:
            names = ", ".join(unavailable)
            self._source_error = f"Нет доступа к документам: {names}. Уберите их из пакета или добавьте заново."
            self.hint.setText(self._source_error)
        elif missing_engines:
            names = ", ".join(missing_engines)
            self.hint.setText(f"Для предпросмотра нужны {names}. Можно объединить документы целиком.")
        elif formats_match:
            self.hint.setText("Загрузка всех страниц…")
            self._preview_pending = True
            self._start_preview()
        self.hint.setVisible(bool(unavailable or missing_engines or formats_match))
        self._update_summary()
        self.ready_changed.emit()

    def _start_preview(self) -> None:
        if self.loader is not None or not self._preview_pending:
            return
        self._preview_pending = False
        generation = self.generation
        loader = self.loader = ThumbnailLoader([f.path for f in self.files], self)
        failed = []

        def append(source, page, image):
            if generation != self.generation:
                return
            position = self.pages.count() + 1
            item = QListWidgetItem(
                QIcon(QPixmap.fromImage(image)), f"{position}. {self.files[source].name}\nСтраница {page + 1}"
            )
            item.setData(Qt.ItemDataRole.UserRole, (source, page))
            item.setToolTip(f"{self.files[source].path}\nСтраница {page + 1}")
            self.pages.addItem(item)

        def error(message):
            if generation == self.generation:
                failed.append(message)
                self.pages.clear()
                self.hint.setText(f"Предпросмотр недоступен. Можно объединить документы целиком. {message}")
                self.hint.show()

        def finished():
            self.loader = None
            loader.deleteLater()
            if generation == self.generation:
                self.ready = not failed and self.pages.count() > 0
                if self.ready:
                    self.hint.setText(self._reset_message)
                    self.hint.setVisible(self.page_selection_reset)
                self._update_summary()
                self.ready_changed.emit()
            self._start_preview()
            if self.loader is None:
                self.preview_idle.emit()

        loader.thumbnail.connect(append, Qt.ConnectionType.QueuedConnection)
        loader.failed.connect(error, Qt.ConnectionType.QueuedConnection)
        loader.finished.connect(finished, Qt.ConnectionType.QueuedConnection)
        loader.start()

    def renumber(self):
        for i in range(self.pages.count()):
            item = self.pages.item(i)
            source, page = item.data(Qt.ItemDataRole.UserRole)
            item.setText(f"{i + 1}. {self.files[source].name}\nСтраница {page + 1}")

    def page_order(self):
        selected = self.pages.selectedItems()
        use_selection = len(selected) >= 2
        return tuple(
            tuple(self.pages.item(i).data(Qt.ItemDataRole.UserRole))
            for i in range(self.pages.count())
            if not use_selection or self.pages.item(i).isSelected()
        )

    def custom_page_order(self) -> tuple[tuple[int, int], ...]:
        if not self.ready:
            return ()
        order = self.page_order()
        if len(order) == self.pages.count() and list(order) == sorted(order):
            return ()
        return order


def choose_merge_pages(parent, files, source_format):
    dialog = QDialog(parent)
    setup_standard_dialog(dialog, title="Порядок страниц", width=760, height=510)
    layout = QVBoxLayout(dialog)
    hint = QLabel("Загрузка миниатюр…")
    hint.setWordWrap(True)
    layout.addWidget(hint)
    pages = PageList(dialog)
    layout.addWidget(pages)
    controls = QHBoxLayout()
    for label, offset in (("← Раньше", -1), ("Позже →", 1)):
        button = QPushButton(label)
        button.clicked.connect(lambda checked=False, step=offset: pages.move_current(pages.currentRow() + step))
        controls.addWidget(button)
    layout.addLayout(controls)
    buttons = QHBoxLayout()
    cancel = QPushButton("Отмена", dialog)
    setup_standard_secondary_button(cancel)
    cancel.clicked.connect(dialog.reject)
    buttons.addWidget(cancel)
    proceed = QPushButton("Продолжить")
    setup_standard_primary_button(proceed)
    proceed.clicked.connect(dialog.accept)
    proceed.setEnabled(False)
    buttons.addWidget(proceed)
    layout.addLayout(buttons)
    paths = [file.path for file in files]
    original = []
    loader = ThumbnailLoader(paths, dialog)

    def renumber():
        for position in range(pages.count()):
            item = pages.item(position)
            source, page = item.data(Qt.ItemDataRole.UserRole)
            item.setText(f"{position + 1}. {Path(paths[source]).name}\nСтраница {page + 1}")

    pages.order_changed.connect(renumber)

    def append(source, page, image):
        key = (source, page)
        original.append(key)
        text = f"{pages.count() + 1}. {Path(paths[source]).name}\nСтраница {page + 1}"
        item = QListWidgetItem(QIcon(QPixmap.fromImage(image)), text)
        item.setToolTip(f"{paths[source]}\nСтраница {page + 1}")
        item.setData(Qt.ItemDataRole.UserRole, key)
        pages.addItem(item)

    def ready():
        if pages.isEnabled():
            message = "Перетащите страницы или используйте кнопки. Порядок результата: слева направо, сверху вниз."
            hint.setText(message)
        proceed.setEnabled(pages.isEnabled() and pages.count() > 0)

    def failed(message):
        pages.clear()
        pages.setEnabled(False)
        hint.setText(f"Не удалось загрузить миниатюры: {message}\nЗакройте окно и проверьте исходные документы.")

    loader.thumbnail.connect(append, Qt.ConnectionType.QueuedConnection)
    loader.failed.connect(failed, Qt.ConnectionType.QueuedConnection)
    loader.finished.connect(ready, Qt.ConnectionType.QueuedConnection)
    loader.start()
    try:
        if dialog.exec() != QDialog.DialogCode.Accepted:
            return None
        order = tuple(tuple(pages.item(i).data(Qt.ItemDataRole.UserRole)) for i in range(pages.count()))
        return order if order != tuple(original) else ()
    finally:
        loader.requestInterruption()
        loader.finished.connect(dialog.deleteLater, Qt.ConnectionType.QueuedConnection)
        if loader.isFinished():
            dialog.deleteLater()
