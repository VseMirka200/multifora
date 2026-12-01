import os

from PySide6.QtCore import QEvent, Qt, QTimer
from PySide6.QtGui import QIcon
from PySide6.QtWidgets import (
    QAbstractItemView,
    QApplication,
    QFileDialog,
    QFrame,
    QHBoxLayout,
    QLabel,
    QMainWindow,
    QSizePolicy,
    QStyle,
    QStyleOptionButton,
    QVBoxLayout,
    QWidget,
)
from PySide6.QtWidgets import (
    QMessageBox as QMessageBox,
)
from shiboken6 import isValid

from app.config.app_identity import APP_WINDOW_TITLE
from app.infrastructure.app_data import _debug_log, _log_ignored_error
from app.infrastructure.app_icons import _get_app_icon_qt_path
from app.infrastructure.app_ipc import _drain_queued_files
from app.infrastructure.ipc_server import LocalFileServer
from app.ui.conversion_formats import (
    build_file_dialog_filter,
    category_for_file_type,
    format_for_path,
    matches_format,
    source_formats_for_category,
)
from app.ui.file_table import FileListWidget, operation_file_items
from app.ui.message_boxes import install_warning_suppression_hook
from app.ui.mixins import (
    AppearanceMixin,
    ConversionActionsMixin,
    FileListActionsMixin,
    FileListContextMixin,
    FileListPreviewMixin,
    LifecycleMixin,
    LoggingMixin,
    OperationLifecycleMixin,
    OperationsCompressUiMixin,
    OperationsTabLayoutMixin,
    QueueFiltersMixin,
    SettingsPanelMixin,
    TemplateApplyMixin,
    TemplateLibraryMixin,
    TemplateParamsBaseMixin,
    TemplateParamsNumberingMixin,
    TemplateParamsTextMixin,
    WindowsIntegrationMixin,
    WorkerOpsMixin,
)
from app.ui.operation_controller import OperationController
from app.ui.operation_result_panel import OperationResultPanel
from app.ui.qt_utils import signals_blocked
from app.ui.ui_icons import apply_window_icons, ui_icon
from app.ui.ui_styles import (
    APP_MARGINS,
    FILE_INFO_LABEL_STYLE,
    FILE_LIST_HEADER_HEIGHT,
    MARGINS_NONE,
    PAGE_SECTION_SPACING,
    SPACE_LG,
    SPACE_MD,
    SPACE_NONE,
    SPACE_SM,
    SPLITTER_GRIP_LABEL_STYLE,
    build_drop_zone_hint_style,
    build_drop_zone_overlay_style,
    build_drop_zone_surface_style,
    build_file_info_separator_style,
    build_workspace_style,
)
from app.ui.widgets.buttons import (
    IconButton,
    refresh_standard_button_styles,
    setup_standard_primary_button,
    setup_standard_secondary_button,
)
from app.ui.widgets.fields import apply_standard_field_style, refresh_standard_field_styles
from app.ui.widgets.workspace import DropZoneOverlay, LoggingStatusBar


class MultiforaMainWindow(
    LifecycleMixin,
    LoggingMixin,
    WorkerOpsMixin,
    WindowsIntegrationMixin,
    TemplateParamsBaseMixin,
    TemplateParamsTextMixin,
    TemplateParamsNumberingMixin,
    TemplateApplyMixin,
    TemplateLibraryMixin,
    FileListActionsMixin,
    FileListContextMixin,
    FileListPreviewMixin,
    AppearanceMixin,
    SettingsPanelMixin,
    OperationsTabLayoutMixin,
    OperationsCompressUiMixin,
    ConversionActionsMixin,
    OperationLifecycleMixin,
    QueueFiltersMixin,
    QMainWindow,
):
    """Главное окно Мультифора"""

    def __init__(self):
        super().__init__()
        try:
            icon_path = _get_app_icon_qt_path()
            if icon_path:
                self.setWindowIcon(QIcon(icon_path))
        except Exception as e:
            _debug_log(f"Ошибка установки иконки окна: {e}")
        self.files = []
        self._operations = OperationController()
        self.current_template = ""
        self.windows_context_menu_enabled = False
        self.desktop_shortcut_enabled = False
        self.start_menu_shortcut_enabled = False
        self.disable_warning_dialogs = False
        self.theme_mode = "system"
        self._ipc_file_server: LocalFileServer | None = None
        self._log_lines = []
        self.max_log_lines = 1000
        self._log_file_path = None
        self._pending_close = False
        self._pending_preview_close = False
        self._operation_errors = []
        self._pending_window_geometry = None
        self._pending_window_pos = None
        self._pending_window_size = None
        self._pending_window_maximized = False
        self._geometry_restore_applied = False
        self._header_compact_mode = None
        self._column_sort_section = None
        self._column_sort_order = Qt.SortOrder.AscendingOrder
        self._splitter_grip_label = None
        self.init_logging()
        install_warning_suppression_hook()

        self.initial_load_complete = False

        self.init_ui()
        self.attach_action_logging()
        self._settings_save_timer = QTimer(self)
        self._settings_save_timer.setSingleShot(True)
        self._settings_save_timer.setInterval(250)
        self._settings_save_timer.timeout.connect(self._save_settings_if_ready)
        self.load_settings()
        self.ensure_context_menu_registration()
        self.update_template_combo()
        pending_template_session = getattr(
            self, "_pending_template_session_state", None
        )
        if pending_template_session:
            try:
                self.restore_template_session_state(pending_template_session)
            except Exception as e:
                _debug_log(f"Ошибка восстановления шаблона сессии: {e}")
        self.update_file_info()

        self.create_ipc_server()

        QTimer.singleShot(0, self.process_startup_queue)
        self.queue_timer = QTimer(self)
        self.queue_timer.setInterval(500)
        self.queue_timer.timeout.connect(self.process_startup_queue)
        self.queue_timer.start()

        self._queue_paths_refresh_timer = QTimer(self)
        self._queue_paths_refresh_timer.setInterval(5000)
        self._queue_paths_refresh_timer.timeout.connect(self.refresh_queue_paths)
        self._queue_paths_refresh_timer.start()

        QTimer.singleShot(1500, self.check_updates_on_startup)

    def create_ipc_server(self):
        self._ipc_file_server = LocalFileServer(self.log_event, self)
        self._ipc_file_server.files_queued.connect(self._bring_main_window_to_front)
        self._ipc_file_server.files_received.connect(self._receive_ipc_batch)
        self._ipc_file_server.start()

    def _add_files_with_source_message(
        self, file_paths: list[str], source_suffix: str
    ) -> bool:
        """Добавляет файлы и показывает унифицированный статус по источнику."""
        if not file_paths:
            return False
        self.add_files(file_paths)
        self.log_event(f"Получено {self._ru_files_label(len(file_paths))} {source_suffix}")
        return True

    def _bring_main_window_to_front(self) -> None:
        """Поднимает окно поверх остальных и снимает состояние свёрнутости."""
        self.show()
        self.activateWindow()
        self.raise_()
        self.setWindowState(
            self.windowState() & ~Qt.WindowState.WindowMinimized
            | Qt.WindowState.WindowActive
        )

    def add_files_from_ipc(self, file_paths):
        if self._ipc_file_server is not None:
            self._ipc_file_server.enqueue(file_paths)

    def _receive_ipc_batch(self, file_paths):
        self._add_files_with_source_message(file_paths, "через контекстное меню")

    def process_startup_queue(self):
        """Забирает файлы из очереди и добавляет в список."""
        files = _drain_queued_files()
        self._add_files_with_source_message(files, "из очереди")

    @staticmethod
    def _ru_files_label(count: int) -> str:
        n = abs(int(count)) % 100
        n1 = n % 10
        if 11 <= n <= 14:
            word = "файлов"
        elif n1 == 1:
            word = "файл"
        elif 2 <= n1 <= 4:
            word = "файла"
        else:
            word = "файлов"
        return f"{count} {word}"

    def refresh_preview_panel(self):
        if not hasattr(self, "list_files") or self.list_files is None:
            return
        try:
            self.list_files.refresh()
        except Exception as error:
            _log_ignored_error(
                "MultiforaMainWindow.refresh_preview_panel", error
            )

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

    def _create_settings_panel_host(self) -> None:
        """Создаёт контейнер панели настроек."""
        self.settings_panel_host = QFrame()
        self.settings_panel_host.setObjectName("settings_panel_host")
        self.settings_panel_host.setVisible(False)
        self.settings_panel_host.setSizePolicy(
            QSizePolicy.Policy.Expanding,
            QSizePolicy.Policy.Expanding,
        )
        self.settings_panel_host.setStyleSheet("QFrame#settings_panel_host { background: transparent; border: none; }")
        self.settings_panel_host_layout = QVBoxLayout(self.settings_panel_host)
        self.settings_panel_host_layout.setContentsMargins(*MARGINS_NONE)
        self.settings_panel_host_layout.setSpacing(SPACE_NONE)

    def _create_ribbon(self, main_layout, content_layout):
        self.ribbon_panel = self.create_operations_tab()
        main_layout.addWidget(self.operations_header_widget)
        content_layout.addWidget(self.ribbon_panel)
        self.support_page = self._create_support_page()
        self.settings_panel_host_layout.addWidget(self.support_page)
        self.support_page.hide()
        if (
            not hasattr(self, "settings_panel_widget")
            or self.settings_panel_widget is None
        ):
            self.settings_panel_widget = self.create_settings_tab()
        if self.settings_panel_widget.parent() is not self.settings_panel_host:
            self.settings_panel_widget.setParent(None)
            self.settings_panel_host_layout.addWidget(
                self.settings_panel_widget
            )
        if (
            not hasattr(self, "help_panel_widget")
            or self.help_panel_widget is None
        ):
            self.help_panel_widget = self.create_help_tab()
        if self.help_panel_widget.parent() is not self.settings_panel_host:
            self.help_panel_widget.setParent(None)
            self.settings_panel_host_layout.addWidget(self.help_panel_widget)
        self.help_panel_widget.setVisible(False)

        content_layout.addWidget(self.settings_panel_host)

    def _create_file_list_widget(
        self, files_panel_layout: QVBoxLayout
    ) -> None:
        self.list_files = FileListWidget()
        self.list_files.setObjectName("files_list")
        self.list_files.setAccessibleName("Очередь файлов")
        self.list_files.model().full_path_tooltip = True
        self.list_files.setFrameShape(QFrame.Shape.NoFrame)
        self.list_files.setWordWrap(False)
        self.list_files.setTextElideMode(Qt.TextElideMode.ElideRight)
        self.list_files.setVerticalScrollMode(
            QAbstractItemView.ScrollMode.ScrollPerPixel
        )

        apply_standard_field_style(self.list_files)
        self.list_files.setProperty("preview_mode", True)
        self.list_files.filesDropped.connect(self.add_files)
        self.list_files.itemDoubleClicked.connect(self.open_file)
        self.list_files.itemSelectionChanged.connect(
            self._on_file_checks_changed
        )
        self.list_files.orderChanged.connect(self.on_list_order_changed)
        self.list_files.deleteRequested.connect(
            self.remove_selected_files_from_list
        )
        self.list_files.openRequested.connect(self.open_selected_items)
        self.list_files.copyRequested.connect(
            self.copy_selected_files_to_clipboard
        )
        self.list_files.renameRequested.connect(self.rename_selected_item)
        table_header = self.list_files.horizontalHeader()
        table_header.setDefaultAlignment(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter)
        table_header.setSectionsClickable(True)
        table_header.setSortIndicatorShown(False)
        table_header.sectionClicked.connect(self.on_file_header_clicked)
        self.list_files.setContextMenuPolicy(
            Qt.ContextMenuPolicy.CustomContextMenu
        )
        self.list_files.customContextMenuRequested.connect(
            self.show_file_context_menu
        )
        files_panel_layout.addWidget(self.list_files, 1)
        from app.ui.merge_pages import MergePagesPanel
        self.merge_pages_panel = MergePagesPanel(self)
        self.merge_pages_panel.hide()
        self.merge_pages_panel.ready_changed.connect(self._update_merge_button_state)
        QApplication.instance().aboutToQuit.connect(self.merge_pages_panel.wait_for_shutdown)
        files_panel_layout.addWidget(self.merge_pages_panel, 1)

    def _create_drop_zone(self, files_panel: QWidget) -> None:
        self.drop_zone_controls = DropZoneOverlay(files_panel)
        self.drop_zone_controls.setObjectName("drop_zone_overlay")
        self.drop_zone_controls.setAcceptDrops(True)
        self.drop_zone_controls.installEventFilter(self)
        self.drop_zone_controls.setStyleSheet(
            build_drop_zone_overlay_style("dark")
        )
        drop_zone_layout = QVBoxLayout(self.drop_zone_controls)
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
        self.btn_add_files.clicked.connect(self.select_files)
        self.btn_add_folder = IconButton("Добавить папки")
        setup_standard_secondary_button(self.btn_add_folder, expand=False)
        self.btn_add_folder.clicked.connect(self.select_folder)
        for button in (self.btn_add_files, self.btn_add_folder):
            # Иконки присваиваются позже через apply_window_icons(). Пока
            # не фиксируем ширину: иначе текст измерится без иконки и обрежется.
            button.setSizePolicy(QSizePolicy.Policy.Fixed, QSizePolicy.Policy.Fixed)
            drop_buttons_row.addWidget(button)
        drop_buttons_row.addStretch()
        drop_zone_layout.addLayout(drop_buttons_row)
        self.btn_reset_queue_filters = IconButton("Сбросить фильтры")
        setup_standard_secondary_button(self.btn_reset_queue_filters)
        self.btn_reset_queue_filters.clicked.connect(self._reset_queue_filters)
        drop_zone_layout.addWidget(self.btn_reset_queue_filters)
        self.btn_show_all_queue_files = IconButton("Показать общую очередь")
        setup_standard_secondary_button(self.btn_show_all_queue_files)
        self.btn_show_all_queue_files.clicked.connect(lambda: self.operations_tab_bar.setCurrentIndex(0))
        drop_zone_layout.addWidget(self.btn_show_all_queue_files)
        drop_zone_layout.addStretch()

    def _connect_drop_zone_updates(self, files_panel: QWidget) -> None:
        model = self.list_files.model()
        model.rowsInserted.connect(
            lambda *_args: self._update_drop_zone_controls()
        )
        model.rowsRemoved.connect(
            lambda *_args: self._update_drop_zone_controls()
        )
        model.modelReset.connect(
            lambda *_args: self._update_drop_zone_controls()
        )
        files_panel.installEventFilter(self)
        self.list_files.installEventFilter(self)
        self.list_files.viewport().installEventFilter(self)
        # Во вкладке объединения список файлов скрыт, а рабочую область
        # занимает MergePagesPanel. Следим за его геометрией отдельно:
        # иначе оверлей рассчитывается по скрытому viewport списка и
        # смещается влево относительно видимой рабочей области.
        if hasattr(self, "merge_pages_panel"):
            merge_panel = self.merge_pages_panel
            # В режиме объединения принимать внешние файлы на всей площади
            # панели и на дочерних виджетах (подсказка, список, viewport и т.д.).
            # Так QLabel и другие дочерние элементы не перехватывают drag&drop.
            for target in (merge_panel, *merge_panel.findChildren(QWidget)):
                target.setAcceptDrops(True)
                target.installEventFilter(self)
        self._update_drop_zone_controls()
        QTimer.singleShot(0, self._update_drop_zone_controls)

    def _create_files_preview(
        self,
        right_layout: QVBoxLayout,
    ) -> None:
        files_preview_row = QWidget()
        files_preview_row.setSizePolicy(
            QSizePolicy.Policy.Expanding,
            QSizePolicy.Policy.Expanding,
        )
        files_preview_layout = QHBoxLayout(files_preview_row)
        files_preview_layout.setContentsMargins(*MARGINS_NONE)
        files_preview_layout.setSpacing(SPACE_SM)

        files_panel = QWidget()
        self.files_panel = files_panel
        files_panel.setSizePolicy(
            QSizePolicy.Policy.Expanding,
            QSizePolicy.Policy.Expanding,
        )
        files_panel.setObjectName("drop_zone_surface")
        files_panel.setStyleSheet(build_drop_zone_surface_style("light"))
        files_panel_layout = QVBoxLayout(files_panel)
        files_panel_layout.setContentsMargins(1, 1, 1, 1)
        files_panel_layout.setSpacing(SPACE_NONE)

        self._create_file_list_widget(files_panel_layout)
        self._create_drop_zone(files_panel)
        self._connect_drop_zone_updates(files_panel)

        files_preview_layout.addWidget(files_panel, 1)
        right_layout.addWidget(files_preview_row, 1)

    def _create_file_info_layout(self) -> QHBoxLayout:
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

        self.label_total_size = self._setup_info_label(
            QLabel("Всего: 0 МБ")
        )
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
        self.btn_locate_rename_issue.clicked.connect(self._locate_rename_issue)
        self.btn_locate_rename_issue.hide()
        status.addWidget(self.btn_locate_rename_issue)
        info_layout.addWidget(self.rename_status_group)
        self.rename_status_group.setVisible(self._active_operation_id() == "rename")
        info_layout.addStretch()
        return info_layout

    def _create_right_panel(self) -> QWidget:
        """Создаёт панель поиска, списка файлов и сводной информации."""
        right_widget = QWidget()
        right_layout = QVBoxLayout(right_widget)
        right_layout.setContentsMargins(*MARGINS_NONE)
        right_layout.setSpacing(PAGE_SECTION_SPACING)

        list_header = self._create_list_header()
        right_layout.addLayout(list_header)
        self._create_files_preview(right_layout)
        self._create_progress_dialog()
        info_panel = QFrame()
        info_panel.setObjectName("file_info_panel")
        summary_layout = QVBoxLayout(info_panel)
        summary_layout.setContentsMargins(0, 0, 0, 0)
        summary_layout.setSpacing(SPACE_MD)
        info_row = self._create_file_info_layout()
        self.btn_clear_active_filters = IconButton("Сбросить фильтры")
        setup_standard_secondary_button(self.btn_clear_active_filters, expand=False)
        self.btn_clear_active_filters.clicked.connect(self._reset_queue_filters)
        self.btn_clear_active_filters.hide()
        info_row.addWidget(self.btn_clear_active_filters)
        summary_layout.addLayout(info_row)
        self._filter_button_timer = QTimer(self)
        self._filter_button_timer.setSingleShot(True)
        self._filter_button_timer.timeout.connect(self._refresh_filter_button)
        self.operation_result_panel = OperationResultPanel()
        self.operation_result_panel.retry_requested.connect(self._retry_failed_operation)
        self.launch_buttons = {
            "rename": self.btn_apply_rename,
            "convert": self.btn_convert,
            "compress": self.btn_compress,
            "merge": self.btn_merge,
        }
        for button in self.launch_buttons.values():
            self.operation_result_panel.launch_stack.addWidget(button)
        self.operation_result_panel.launch_stack.setCurrentWidget(self.launch_buttons[self._active_operation_id()])
        summary_layout.addWidget(self.operation_result_panel)
        right_layout.addWidget(info_panel)
        return right_widget

    def _create_status_bar(self) -> None:
        self.status_bar = LoggingStatusBar()
        self.status_bar.messageLogged.connect(self.on_status_message_logged)
        self.setStatusBar(self.status_bar)
        self.status_bar.setSizeGripEnabled(False)
        self.status_bar.setContentsMargins(*MARGINS_NONE)
        self.status_bar.hide()
        self.status_bar.showMessage(
            "Готово. Перетащите файлы/папки в список или используйте кнопки добавления."
        )

    def init_ui(self) -> None:
        """Создаёт основную структуру интерфейса приложения."""
        self.setWindowTitle(APP_WINDOW_TITLE)
        self.resize(1200, 700)

        central = QWidget()
        central.setObjectName("workspace")
        self.setCentralWidget(central)
        main_layout = QVBoxLayout(central)
        main_layout.setContentsMargins(0, APP_MARGINS[1], 0, APP_MARGINS[3])
        main_layout.setSpacing(PAGE_SECTION_SPACING)

        self._create_settings_panel_host()
        content_widget = QWidget()
        content_layout = QVBoxLayout(content_widget)
        content_layout.setContentsMargins(APP_MARGINS[0], 0, APP_MARGINS[2], 0)
        content_layout.setSpacing(PAGE_SECTION_SPACING)
        self._create_ribbon(main_layout, content_layout)
        self.queue_panel = self._create_right_panel()
        content_layout.addWidget(self.queue_panel, 1)
        main_layout.addWidget(content_widget, 1)
        self._create_status_bar()

        self.setMinimumSize(900, 550)
        self.apply_theme_mode(self.theme_mode)
        self.setup_system_theme_tracking()
        self._update_header_compact_mode()
        self._schedule_filter_button_refresh()

    def showEvent(self, event):
        super().showEvent(event)
        has_pending_geometry = (
            getattr(self, "_pending_window_geometry", None)
            or getattr(self, "_pending_window_pos", None)
            or getattr(self, "_pending_window_size", None)
            or getattr(self, "_pending_window_maximized", False)
        )
        if has_pending_geometry:
            QTimer.singleShot(100, self._restore_window_geometry_from_pending)
        else:
            QTimer.singleShot(
                150, lambda: setattr(self, "initial_load_complete", True)
            )

    def _restore_window_geometry_from_pending(self):
        if self._geometry_restore_applied:
            return
        self._geometry_restore_applied = True
        self._restoring_window_geometry = True
        try:
            pending_pos = getattr(self, "_pending_window_pos", None)
            pending_size = getattr(self, "_pending_window_size", None)
            pending_geom = getattr(self, "_pending_window_geometry", None)

            applied = False
            if pending_pos is not None:
                try:
                    if pending_size is not None:
                        self.setGeometry(*pending_pos, *pending_size)
                    else:
                        self.move(*pending_pos)
                    applied = True
                except (RuntimeError, TypeError, OverflowError) as error:
                    _log_ignored_error("восстановления положения окна", error)

            if not applied and isinstance(pending_geom, str) and pending_geom:
                try:
                    applied = bool(
                        self.restoreGeometry(bytes.fromhex(pending_geom))
                    )
                except Exception as e:
                    _debug_log(f"Error restoring window geometry: {e}")

            if not applied and not getattr(
                self, "_pending_window_maximized", False
            ):
                try:
                    self.setGeometry(100, 100, 1200, 700)
                except Exception as error:
                    _log_ignored_error(
                        "MultiforaMainWindow._restore_window_geometry_from_pending",
                        error,
                    )

            if getattr(self, "_pending_window_maximized", False):
                try:
                    self.setWindowState(
                        self.windowState() | Qt.WindowState.WindowMaximized
                    )
                except Exception as e:
                    _debug_log(f"Error restoring maximized state: {e}")
        finally:
            self._restoring_window_geometry = False
            self.initial_load_complete = True

    def _fit_drop_zone_button_labels(self):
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
                content_rect = button.style().subElementRect(
                    QStyle.SubElement.SE_PushButtonContents, option, button
                )
                if content_rect.width() >= needed:
                    break
                width += max(4, needed - content_rect.width())
            button.setFixedWidth(width)

    def _apply_theme_runtime_widgets(self):
        mode = getattr(self, "_effective_theme_mode", "dark")
        apply_window_icons(self, mode)
        self._fit_drop_zone_button_labels()
        try:
            if callable(
                getattr(self, "_apply_operations_tab_bar_theme", None)
            ):
                self._apply_operations_tab_bar_theme(mode)
        except Exception as error:
            _log_ignored_error(
                "MultiforaMainWindow._apply_theme_runtime_widgets", error
            )
        for separator in getattr(self, "_file_info_separators", []):
            try:
                separator.setStyleSheet(build_file_info_separator_style(mode))
            except Exception as error:
                _log_ignored_error(
                    "MultiforaMainWindow._apply_theme_runtime_widgets", error
                )
        # Кнопки фильтров хранят маркер темы для локального оформления самих полей.
        # Выпадающие меню получают оформление из общего стиля приложения.
        for widget_name in ("btn_ext_filter", "btn_type_filter"):
            widget = getattr(self, widget_name, None)
            if widget is not None:
                try:
                    widget._effective_theme_mode = mode
                except Exception as error:
                    _log_ignored_error(
                        "MultiforaMainWindow._apply_theme_runtime_widgets",
                        error,
                    )
        if (
            hasattr(self, "progress_dialog")
            and self.progress_dialog is not None
        ):
            self.progress_dialog._effective_theme_mode = mode
        try:
            refresh_standard_button_styles(self)
            refresh_standard_field_styles(self)
        except Exception as error:
            _log_ignored_error(
                "MultiforaMainWindow._apply_theme_runtime_widgets", error
            )
        if (
            hasattr(self, "_splitter_grip_label")
            and self._splitter_grip_label is not None
        ):
            self._splitter_grip_label.setStyleSheet(SPLITTER_GRIP_LABEL_STYLE)
        if hasattr(self, "files_panel") and self.files_panel is not None:
            self.files_panel.setStyleSheet(build_drop_zone_surface_style(mode))
        if (
            hasattr(self, "drop_zone_controls")
            and self.drop_zone_controls is not None
        ):
            self.drop_zone_controls.setStyleSheet(
                build_drop_zone_overlay_style(mode)
            )
            if hasattr(self, "drop_zone_hint_label"):
                self.drop_zone_hint_label.setStyleSheet(
                    build_drop_zone_hint_style(mode)
                )
        self.drop_document.setPixmap(ui_icon("document", mode).pixmap(36, 36))
        self.centralWidget().setStyleSheet(build_workspace_style(mode))
        self.list_files.horizontalHeader().setFixedHeight(FILE_LIST_HEADER_HEIGHT)



    def _schedule_settings_save(self):
        if not getattr(self, "initial_load_complete", False):
            return
        if hasattr(self, "_settings_save_timer"):
            self._settings_save_timer.start()

    def _save_settings_if_ready(self):
        if not getattr(self, "initial_load_complete", False):
            return
        try:
            self.save_settings()
        except Exception as e:
            _debug_log(f"Ошибка автосохранения настроек: {e}")

    def _update_header_compact_mode(self):
        self._resize_queue_columns()
        compact = self.width() < 1080
        if self._header_compact_mode == compact:
            return
        self._header_compact_mode = compact

        if hasattr(self, "_list_header_type_label"):
            self._list_header_type_label.setVisible(False)
        if hasattr(self, "_list_header_ext_label"):
            self._list_header_ext_label.setVisible(False)
        if hasattr(self, "_list_header_search_label"):
            self._list_header_search_label.setVisible(False)
        if hasattr(self, "_list_header_layout"):
            layout = self._list_header_layout
            try:
                layout.setColumnStretch(0, 0)
                layout.setColumnStretch(1, 0)
                layout.setColumnStretch(2, 1)
            except Exception as error:
                _log_ignored_error(
                    "MultiforaMainWindow._update_header_compact_mode", error
                )

    def _resize_queue_columns(self, *_args):
        table = getattr(self, "list_files", None)
        if table is not None and isValid(table):
            column = table.model().COLUMN_PATH
            hide_path = table.width() < 560
            if table.isColumnHidden(column) != hide_path:
                table.setColumnHidden(column, hide_path)

    def _update_drop_zone_controls(self):
        overlay = getattr(self, "drop_zone_controls", None)
        host = getattr(self, "files_panel", None)
        if host is None or overlay is None or not isValid(host) or not isValid(overlay):
            return
        empty_view = not self.list_files.model().files()
        operation = self._active_operation_id()
        if operation == "merge" and hasattr(self, "merge_pages_panel"):
            self.merge_pages_panel.pages.setVisible(not empty_view)
            # Центрируем область добавления под заголовком предпросмотра.
            active_surface = self.merge_pages_panel.preview_body
        else:
            active_surface = self.list_files.viewport()
        if not empty_view:
            overlay.hide()
            return
        empty_queue = not self.files        unsupported = not empty_queue and not self._files_visible_for_active_operation(self.files)
        if operation == "convert" and unsupported:
            overlay.hide()
            return
        field_rect = active_surface.rect()
        field_rect.moveTopLeft(active_surface.mapTo(host, field_rect.topLeft()))
        card = field_rect.adjusted(8, 6, -8, -6)
        margins = overlay.layout().contentsMargins()
        buttons_width = (
            self.btn_add_files.sizeHint().width()
            + self.btn_add_folder.sizeHint().width()
            + self.drop_buttons_layout.spacing()
            + margins.left()
            + margins.right()
        )
        card.setWidth(min(card.width(), max(420, buttons_width)))
        self.drop_buttons_layout.setDirection(
            QHBoxLayout.Direction.TopToBottom
            if card.width() < buttons_width
            else QHBoxLayout.Direction.LeftToRight
        )
        card.setHeight(min(card.height(), 150))
        card.moveCenter(field_rect.center())
        overlay.setGeometry(card)
        self.drop_document.setVisible(empty_queue and card.height() >= 125)
        self.btn_add_files.setVisible(empty_queue)
        self.btn_add_folder.setVisible(empty_queue)
        self.btn_reset_queue_filters.setVisible(not empty_queue and not unsupported)
        self.btn_show_all_queue_files.setVisible(unsupported)
        if empty_queue:
            message = "Перетащите PDF или DOCX сюда" if operation == "merge" else "Перетащите файлы или папки сюда"
        elif unsupported and operation == "merge":
            message = "Нет документов PDF или DOCX для объединения"
        else:
            message = "Ничего не найдено"
        self.drop_zone_hint_label.setText(message)
        overlay.show()
        overlay.raise_()

    def eventFilter(self, obj, event):
        if (
            hasattr(self, "files_panel")
            and obj is self.files_panel
            and event.type()
            in (
                QEvent.Type.Resize,
                QEvent.Type.Show,
                QEvent.Type.Move,
                QEvent.Type.LayoutRequest,
            )
        ):
            self._update_drop_zone_controls()
        if hasattr(self, "list_files") and isValid(self.list_files):
            viewport = self.list_files.viewport()
            merge_panel = getattr(self, "merge_pages_panel", None)
            merge_pages = getattr(merge_panel, "pages", None)
            merge_body = getattr(merge_panel, "preview_body", None)
            if (
                obj is self.list_files or obj is viewport
                or obj is merge_panel or obj is merge_pages or obj is merge_body
            ) and event.type() in (
                QEvent.Type.Resize,
                QEvent.Type.Show,
                QEvent.Type.Move,
                QEvent.Type.LayoutRequest,
            ):
                self._update_drop_zone_controls()
        merge_panel = getattr(self, "merge_pages_panel", None)
        is_overlay = obj is getattr(self, "drop_zone_controls", None)
        is_merge_surface = (
            self._active_operation_id() == "merge"
            and merge_panel is not None
            and (
                obj is merge_panel
                or (isinstance(obj, QWidget) and merge_panel.isAncestorOf(obj))
            )
        )
        if (is_overlay or is_merge_surface) and event.type() in (
            QEvent.Type.DragEnter,
            QEvent.Type.DragMove,
        ):
            if event.mimeData().hasUrls():
                event.acceptProposedAction()
                return True
        elif (is_overlay or is_merge_surface) and event.type() == QEvent.Type.Drop:
            if event.mimeData().hasUrls():
                paths = []
                for url in event.mimeData().urls():
                    file_path = url.toLocalFile()
                    if file_path and os.path.exists(file_path):
                        paths.append(file_path)
                if paths:
                    self.add_files(paths)
                    event.acceptProposedAction()
                    return True
        elif (is_overlay or is_merge_surface) and event.type() == QEvent.Type.DragLeave:
            event.accept()
            return True
        return super().eventFilter(obj, event)

    def keyPressEvent(self, event):
        if event.key() == Qt.Key.Key_Delete and hasattr(self, "list_files"):
            focus = self.focusWidget()
            viewport = self.list_files.viewport()
            if focus is self.list_files or focus is viewport:
                self.remove_selected_files_from_list()
                event.accept()
                return
        super().keyPressEvent(event)

    def resizeEvent(self, event):
        super().resizeEvent(event)
        self._update_header_compact_mode()
        self._update_drop_zone_controls()
        if not getattr(self, "_restoring_window_geometry", False) and getattr(
            self, "initial_load_complete", False
        ):
            self._schedule_settings_save()

    def moveEvent(self, event):
        super().moveEvent(event)
        if not getattr(self, "_restoring_window_geometry", False) and getattr(
            self, "initial_load_complete", False
        ):
            self._schedule_settings_save()

    def update_converter_from_format(self):
        """Определяет исходный формат до применения фильтра конвертации."""
        category_combo = getattr(self, "convert_file_type_combo", None)
        if category_combo is None:
            return

        selected_files = operation_file_items(
            self.files,
            files_only=True,
            visible_files=self._get_filtered_files(apply_operation_filter=False),
            is_checked=self.list_files.model().is_checked,
        )
        formats_by_category = {}
        for file_item in selected_files:
            file_category = category_for_file_type(file_item.file_type)
            file_format = format_for_path(file_item.path)
            if file_category and file_format in source_formats_for_category(file_category):
                formats_by_category.setdefault(file_category, set()).add(file_format)

        category_label = getattr(self, "_conversion_category_override", None)
        if category_label is None and len(formats_by_category) == 1:
            category_label = next(iter(formats_by_category))
        with signals_blocked(category_combo):
            index = category_combo.findText(category_label) if category_label else 0
            category_combo.setCurrentIndex(max(0, index))
        category_label = category_combo.currentText()

        available_formats = source_formats_for_category(category_label)
        category_source_formats = {
            file_format for item in selected_files
            if (file_format := format_for_path(item.path)) in available_formats
        }

        override = getattr(self, "_conversion_source_override", None)
        selected_source = ""
        if override is not None and override[0] == category_label:
            selected_source = override[1]
        elif len(category_source_formats) == 1:
            selected_source = next(iter(category_source_formats))

        source_combo = self.from_convert_combo
        with signals_blocked(source_combo):
            source_combo.clear()
            source_combo.addItems(available_formats)
            source_combo.setCurrentText(selected_source)
            source_combo.setEnabled(bool(available_formats))

        self.update_to_combo_based_on_from()

    def _on_file_checks_changed(self):
        category = getattr(self, "_conversion_category_override", None)
        source = getattr(self, "_conversion_source_override", None)
        for item in self.list_files.selected_file_items(files_only=True):
            if (category and not self._file_matches_convert_category(item, category)) or (
                source and not matches_format(item.path, source[1])
            ):
                self._conversion_category_override = None
                self._conversion_source_override = None
                break
        self.update_file_list()

    def on_file_selection_changed(self):
        """Обработчик изменения выбора файлов"""
        if hasattr(self, "label_count"):
            self.update_file_info()
        self._update_merge_button_state()
        if callable(getattr(self, "_auto_select_compress_type", None)):
            self._auto_select_compress_type()
        if callable(getattr(self, "_update_compress_button", None)):
            self._update_compress_button()
        if callable(getattr(self, "refresh_active_file_preview", None)):
            self.refresh_active_file_preview()
        elif callable(getattr(self, "refresh_preview_panel", None)):
            self.refresh_preview_panel()
        self._schedule_filter_button_refresh()

    def select_files(self):
        """Выбор файлов для обработки"""
        # Qt-диалог не загружает системные обработчики предпросмотра документов,
        # которые могут удерживать выбранные файлы после закрытия окна выбора.
        options = (
            QFileDialog.Option.ReadOnly
            | QFileDialog.Option.DontUseNativeDialog
            | QFileDialog.Option.DontUseCustomDirectoryIcons
            | QFileDialog.Option.HideNameFilterDetails
        )
        files, _ = QFileDialog.getOpenFileNames(
            self,
            "Выберите файлы",
            "",
            build_file_dialog_filter(),
            options=options,
        )

        if files:
            self.add_files(files)

    def select_folder(self):
        """Выбор папки для добавления в список"""
        options = (
            QFileDialog.Option.ShowDirsOnly
            | QFileDialog.Option.DontUseNativeDialog
            | QFileDialog.Option.DontUseCustomDirectoryIcons
        )
        folder = QFileDialog.getExistingDirectory(
            self, "Выберите папку", "", options=options
        )

        if folder:
            self.add_files([folder])
