from PySide6.QtCore import (
    Qt,
    QUrl,
)
from PySide6.QtGui import QDesktopServices
from PySide6.QtWidgets import (
    QHBoxLayout,
    QSizePolicy,
    QWidget,
)

from app.config.app_identity import (
    GITHUB_NEW_ISSUE_URL,
    GUIDE_URL,
)
from app.ui.operations.compression.panel import CompressionPanelMixin
from app.ui.operations.conversion.panel import ConversionPanel
from app.ui.operations.rename.panel import RenamePanelMixin
from app.ui.ribbon import ResponsiveRibbonPage, RibbonNavigation, RibbonPage, RibbonStack
from app.ui.support_page import SupportPage
from app.ui.theme.control_styles import (
    APP_MARGINS,
    MAIN_BUTTON_HEIGHT,
    SPACE_SM,
    TAB_BAR_HEIGHT,
    build_operations_tab_bar_style,
)
from app.ui.widgets.buttons import IconButton, setup_standard_primary_button
from app.ui.widgets.theme import resolve_widget_theme_mode


class OperationsTabLayoutMixin(CompressionPanelMixin, RenamePanelMixin):
    # Собирает страницы операций; выполнение файловых задач остаётся в обработчиках.

    def _apply_operations_tab_bar_theme(self, theme: str | None = None):
        tab_bar = getattr(self, "operations_tab_bar", None)
        if tab_bar is None:
            return
        effective = resolve_widget_theme_mode(self, theme)
        tab_bar.setStyleSheet(build_operations_tab_bar_style(effective))

    def create_operations_tab(self) -> QWidget:
        """Создаёт контейнер вкладок файловых операций."""
        self.operations_tab_bar = RibbonNavigation()
        self.operations_tab_bar.setFixedHeight(TAB_BAR_HEIGHT)
        self._apply_operations_tab_bar_theme()

        self.operations_header_widget = QWidget()
        self.operations_header_widget.setObjectName("operations_header_widget")
        self.operations_header_widget.setSizePolicy(
            QSizePolicy.Policy.Expanding,
            QSizePolicy.Policy.Fixed,
        )
        header = QHBoxLayout(self.operations_header_widget)
        header.setContentsMargins(APP_MARGINS[0], SPACE_SM, APP_MARGINS[2], SPACE_SM)
        header.setSpacing(0)
        header.addWidget(self.operations_tab_bar)

        self.operations_stack = RibbonStack()
        self._ribbon_collapsed = False
        self.operations_stack.setObjectName("operations_stack")
        self.operations_stack.currentChanged.connect(self.operations_stack.fit_pages)
        self.operations_tab_bar.currentChanged.connect(self._on_operations_tab_changed)

        self.operations_tab_bar.tabBarDoubleClicked.connect(self._toggle_ribbon)
        self._create_rename_operation_page()
        self._create_conversion_operation_page()
        self._create_compression_operation_page()
        self._create_merge_operation_page()
        for button in (self.btn_apply_rename, self.btn_convert, self.btn_compress, self.btn_merge):
            button.setFixedHeight(MAIN_BUTTON_HEIGHT)

        self.operations_tab_bar.layout().addStretch(1)
        self._settings_tab_index = self.operations_stack.count()
        self._add_operations_page(RibbonPage("settings"), "Настройки")
        self._help_tab_index = self.operations_stack.count()
        self._add_operations_page(RibbonPage("help"), "Справка")
        return self.operations_stack

    def _create_support_page(self):
        page = SupportPage()
        self.check_updates_action = page.commands["updates"]
        self.check_updates_action.clicked.connect(self.check_updates_now)
        page.commands["save"].clicked.connect(self.show_operation_log)
        page.commands["help"].clicked.connect(self.show_help_modal)
        page.commands["bug"].clicked.connect(lambda: QDesktopServices.openUrl(QUrl(GITHUB_NEW_ISSUE_URL)))
        page.commands["guide"].clicked.connect(lambda: QDesktopServices.openUrl(QUrl(GUIDE_URL)))
        return page

    def _toggle_ribbon(self, index):
        if 0 <= index < self._settings_tab_index and self.operations_tab_bar.tabData(index) != "merge":
            self._ribbon_collapsed = not self._ribbon_collapsed
            self._sync_ribbon_visibility()

    def _sync_ribbon_visibility(self):
        index = self.operations_tab_bar.currentIndex()
        has_options = 0 <= index < self._settings_tab_index and self.operations_tab_bar.tabData(index) != "merge"
        self.ribbon_panel.setVisible(has_options and not self._ribbon_collapsed)

    def _create_conversion_operation_page(self) -> None:
        panel = ConversionPanel()
        self.conversion_panel = panel
        self.convert_file_type_combo = panel.convert_file_type_combo
        self.from_convert_combo = panel.from_convert_combo
        self.to_convert_combo = panel.to_convert_combo
        self.combo_conversion_output_mode = panel.combo_conversion_output_mode
        self.conversion_output_path_section = panel.output_folder
        self.input_conversion_output_path = panel.output_folder.path_input
        self.btn_select_conversion_output_folder = panel.output_folder.browse_button

        panel.category_changed.connect(self.on_conversion_category_changed)
        panel.source_changed.connect(self.on_conversion_source_changed)
        panel.target_changed.connect(self.update_convert_button_state)
        panel.output_mode_changed.connect(self.on_conversion_output_mode_changed)
        panel.output_folder.height_changed.connect(self.operations_stack.fit_pages, Qt.ConnectionType.QueuedConnection)
        panel.output_folder_requested.connect(self.select_conversion_output_folder)
        panel.conversion_requested.connect(self.convert_files_dual_combo)
        self.on_conversion_output_mode_changed()
        self.btn_convert = panel.btn_convert
        self._add_operations_page(panel, "Конвертация")

    def _create_merge_operation_page(self) -> None:
        """Создаёт страницу объединения документов."""
        self.btn_merge = IconButton("Объединить")
        setup_standard_primary_button(self.btn_merge)
        self.btn_merge.clicked.connect(self.merge_files)
        self.btn_merge.setEnabled(False)
        self._update_merge_button_state()

        self._add_operations_page(RibbonPage("merge"), "Объединение")

    def _add_operations_page(self, page: QWidget, label: str) -> None:
        if isinstance(page, ResponsiveRibbonPage):
            page.options_reflowed.connect(self.operations_stack.fit_pages, Qt.ConnectionType.QueuedConnection)
        self.operations_stack.addWidget(page)
        tab_index = self.operations_tab_bar.addTab(label)
        # Не привязываем логику операций к переводу видимых названий вкладок.
        self.operations_tab_bar.setTabData(tab_index, page.objectName().removesuffix("_page"))
        if self.operations_stack.count() == 1:
            self.operations_tab_bar.setCurrentIndex(0)
            self.operations_stack.setCurrentIndex(0)

    def _on_operations_tab_changed(self, index: int) -> None:
        # Добавление первой вкладки может вызвать currentChanged до создания
        # списка файлов. Обновление списка в этот момент завершило бы процесс
        # из-за исключения в слоте Qt.
        if hasattr(self, "launch_buttons"):
            operation = self.operations_tab_bar.tabData(index)
            self.queue_summary.rename_status_group.setVisible(operation == "rename")
            if operation in self.launch_buttons:
                self.operation_result_panel.launch_stack.setCurrentWidget(self.launch_buttons[operation])
        if not hasattr(self, "list_files"):
            if 0 <= index < self.operations_stack.count():
                self.operations_stack.setCurrentIndex(index)
            return
        if index == self._help_tab_index:
            self._show_header_panel(self.support_page)
            return
        if index == self._settings_tab_index:
            self.show_settings_modal()
            return
        if callable(getattr(self, "sync_file_preview_columns", None)):
            self.sync_file_preview_columns()
        merge = self._active_operation_id() == "merge"
        self._update_file_panel_surface()
        if hasattr(self, "merge_pages_panel"):
            self.list_files.setVisible(not merge)
            self.merge_pages_panel.setVisible(merge)
            if merge:
                self._update_merge_button_state()
        self.list_files.keyboard_reordering_enabled = merge
        if merge:
            self.list_files.set_manual_sorting(True)
        if callable(getattr(self, "hide_settings_panel", None)):
            self.hide_settings_panel()

        stack_index = index
        if 0 <= stack_index < self.operations_stack.count():
            self.operations_stack.setCurrentIndex(stack_index)
            # Допустимые форматы очереди зависят от текущей вкладки.
            if callable(getattr(self, "update_file_list", None)):
                self.update_file_list()
            if callable(getattr(self, "refresh_active_file_preview", None)):
                self.refresh_active_file_preview()
            if callable(getattr(self, "_schedule_settings_save", None)):
                self._schedule_settings_save()
