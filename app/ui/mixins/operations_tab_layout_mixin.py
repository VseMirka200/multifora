from PySide6.QtCore import (
    QEvent,
    Qt,
    QUrl,
    Signal,
)
from PySide6.QtGui import QDesktopServices
from PySide6.QtWidgets import (
    QCheckBox,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QSizePolicy,
    QStackedWidget,
    QVBoxLayout,
    QWidget,
)

from app.config.app_identity import (
    GITHUB_NEW_ISSUE_URL,
    GUIDE_URL,
)
from app.ui.conversion_panel import ConversionPanel
from app.ui.operation_layout import add_labeled_field, create_operation_label
from app.ui.ribbon import RibbonNavigation, RibbonPage, RibbonStack
from app.ui.support_page import SupportPage
from app.ui.ui_styles import (
    APP_MARGINS,
    CHECKBOX_SIZE,
    CONTROL_HEIGHT,
    FIELD_HEIGHT,
    MAIN_BUTTON_HEIGHT,
    MARGINS_NONE,
    PAGE_SECTION_SPACING,
    SPACE_MD,
    SPACE_NONE,
    SPACE_SM,
    TAB_BAR_HEIGHT,
    build_operations_tab_bar_style,
)
from app.ui.widgets.buttons import IconButton, setup_standard_primary_button, setup_standard_secondary_button
from app.ui.widgets.fields import (
    ChoiceButtons,
    MenuLikeComboBox,
    setup_clickable_checkbox_label,
    setup_standard_dropdown,
    setup_standard_form_label,
    setup_standard_line_input,
)
from app.ui.widgets.theme import resolve_widget_theme_mode


class CompressionPage(RibbonPage):
    options_reflowed = Signal()

    def __init__(self, file_type: ChoiceButtons, mode_stack: QStackedWidget):
        super().__init__("compress", with_card=True)
        self.type_field = QWidget()
        type_layout = QVBoxLayout(self.type_field)
        type_layout.setContentsMargins(*MARGINS_NONE)
        add_labeled_field(type_layout, "Тип файлов", file_type).setWordWrap(False)

        self.mode_stack = mode_stack
        # Ширину определяет текущий режим, иначе длинные варианты PDF вытесняют поля изображений.
        mode_stack.setSizePolicy(QSizePolicy.Policy.Ignored, QSizePolicy.Policy.Minimum)
        self.row.addWidget(self.type_field, alignment=Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignTop)
        self.row.addWidget(mode_stack, 1, Qt.AlignmentFlag.AlignTop)
        mode_stack.currentChanged.connect(self._fit_options)

    def event(self, event):
        result = super().event(event)
        if event.type() in (QEvent.Type.Resize, QEvent.Type.Show, QEvent.Type.LayoutRequest):
            self._fit_options()
        return result

    def _fit_options(self):
        needed = (
            self.type_field.sizeHint().width()
            + self.row.spacing()
            + self.mode_stack.currentWidget().minimumSizeHint().width()
        )
        direction = (
            QHBoxLayout.Direction.LeftToRight
            if self.options_layout.contentsRect().width() >= needed
            else QHBoxLayout.Direction.TopToBottom
        )
        if direction != self.row.direction():
            self.row.setDirection(direction)
            self.options_reflowed.emit()


class OperationsTabLayoutMixin:
    # Собирает страницы операций; выполнение файловых задач остаётся в обработчиках.

    def _apply_operations_tab_bar_theme(self, theme: str | None = None):
        tab_bar = getattr(self, "operations_tab_bar", None)
        if tab_bar is None:
            return
        effective = resolve_widget_theme_mode(self, theme)
        tab_bar.setStyleSheet(build_operations_tab_bar_style(effective))

    def _create_operation_hint_label(self, text: str) -> QLabel:
        label = QLabel(text)
        label.setObjectName("tab_hint_label")
        setup_standard_form_label(label)
        # Обычные подписи формы имеют высоту одной строки. Для подсказок
        # это неверно: длинный текст переносится на несколько строк и раньше
        # рисовался поверх следующего элемента.
        label.setMinimumHeight(0)
        label.setMaximumHeight(16777215)
        label.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Preferred)
        label.setAlignment(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignTop)
        return label

    def _create_replace_row(self, checkbox: QCheckBox, tooltip: str, callback) -> QWidget:
        row = QWidget()
        row.setFixedHeight(CONTROL_HEIGHT)
        row.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)
        layout = QHBoxLayout(row)
        layout.setContentsMargins(*MARGINS_NONE)
        layout.setSpacing(SPACE_NONE)
        layout.setAlignment(Qt.AlignmentFlag.AlignVCenter)

        checkbox.setFixedSize(CHECKBOX_SIZE + 2, CHECKBOX_SIZE + 2)
        checkbox.setSizePolicy(QSizePolicy.Policy.Fixed, QSizePolicy.Policy.Fixed)
        checkbox.setToolTip(tooltip)
        checkbox.stateChanged.connect(callback)
        checkbox.setChecked(False)
        layout.addWidget(
            checkbox,
            0,
            Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter,
        )
        layout.addSpacing(SPACE_SM)

        label = QLabel("Заменять файлы")
        label.setFixedHeight(CONTROL_HEIGHT)
        setup_clickable_checkbox_label(label, checkbox, tooltip=tooltip)
        layout.addWidget(label, 0, Qt.AlignmentFlag.AlignVCenter)
        layout.addStretch()
        return row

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

    def _create_rename_operation_page(self) -> None:
        """Создаёт страницу переименования."""
        self.combo_templates = MenuLikeComboBox()
        self.combo_templates.currentTextChanged.connect(self.on_template_selected)
        setup_standard_dropdown(self.combo_templates)

        self.template_params_widget = QWidget()
        self.template_params_widget.setObjectName("template_params_widget")
        self.template_params_widget.setVisible(False)
        self.template_params_layout = QVBoxLayout(self.template_params_widget)
        self.template_params_layout.setContentsMargins(*MARGINS_NONE)
        self.template_params_layout.setSpacing(SPACE_SM)

        self.btn_apply_rename = IconButton("Переименовать")
        self.btn_apply_rename.setAccessibleName("Переименовать")
        self.btn_apply_rename.setToolTip("Переименовать")
        self.btn_apply_rename.clicked.connect(self.apply_rename)
        self.btn_apply_rename.setEnabled(False)

        setup_standard_primary_button(self.btn_apply_rename)
        page = RibbonPage("rename", with_card=True)

        row = page.row
        row.setSpacing(SPACE_MD)
        rule_column = QVBoxLayout()
        rule_column.setSpacing(SPACE_SM)
        add_labeled_field(rule_column, "Правило", self.combo_templates)
        self.template_numbering_mode_field = self.create_numbering_mode_field()
        rule_column.addWidget(self.template_numbering_mode_field)
        row.addLayout(rule_column)
        parameters = QVBoxLayout()
        parameters.setSpacing(SPACE_SM)
        parameters.addWidget(self.template_params_widget)
        row.addLayout(parameters, 3)
        row.setAlignment(rule_column, Qt.AlignmentFlag.AlignTop)
        self._add_operations_page(page, "Переименование")
        QWidget.setTabOrder(self.combo_templates, self.template_numbering_mode_field)

    def _create_conversion_operation_page(self) -> None:
        panel = ConversionPanel()
        self.conversion_panel = panel
        self.convert_file_type_combo = panel.convert_file_type_combo
        self.from_convert_combo = panel.from_convert_combo
        self.to_convert_combo = panel.to_convert_combo
        self.combo_conversion_output_mode = panel.combo_conversion_output_mode
        self.input_conversion_output_path = panel.input_conversion_output_path
        self.btn_select_conversion_output_folder = panel.btn_select_conversion_output_folder
        self.conversion_output_path_section = panel.conversion_output_path_section

        panel.category_changed.connect(self.on_conversion_category_changed)
        panel.source_changed.connect(self.on_conversion_source_changed)
        panel.target_changed.connect(self.update_convert_button_state)
        panel.output_mode_changed.connect(self.on_conversion_output_mode_changed)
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

    def _create_pdf_compression_mode(self) -> QWidget:
        """Создаёт набор элементов для сжатия PDF."""
        self.pdf_mode_widget = QWidget()
        pdf_mode_layout = QVBoxLayout(self.pdf_mode_widget)
        pdf_mode_layout.setSpacing(SPACE_NONE)
        pdf_mode_layout.setContentsMargins(*MARGINS_NONE)

        self.combo_pdf_method = ChoiceButtons(
            (
                ("Авто (рекомендуется)", "auto"),
                ("Максимальное сжатие", "max"),
                ("Сохранить качество", "quality"),
                ("Только оптимизация", "optimize"),
            )
        )
        self.combo_pdf_method.currentIndexChanged.connect(self._refresh_compression_preview_if_available)
        add_labeled_field(
            pdf_mode_layout,
            "Метод сжатия PDF",
            self.combo_pdf_method,
        ).setWordWrap(False)

        self.checkbox_replace_pdf = QCheckBox()
        self.replace_pdf_row = self._create_replace_row(
            self.checkbox_replace_pdf,
            "Исходный PDF будет перезаписан сжатой версией",
            self._refresh_compression_preview_if_available,
        )

        pdf_mode_layout.addWidget(self.replace_pdf_row)
        return self.pdf_mode_widget

    def _create_image_compression_mode(self) -> QWidget:
        """Создаёт набор элементов для сжатия изображений."""
        self.image_mode_widget = QWidget()
        image_mode_layout = QVBoxLayout(self.image_mode_widget)
        image_mode_layout.setContentsMargins(*MARGINS_NONE)
        image_mode_layout.setSpacing(SPACE_SM)

        self.combo_compression_level = ChoiceButtons(
            tuple((f"{level}%", level) for level in (40, 65, 85, 95)),
            accessible_name="Качество JPEG и WebP",
            current=2,
        )
        self.combo_compression_level.currentIndexChanged.connect(self._refresh_compression_preview_if_available)
        self.image_optimization_method = QLineEdit("Автоматически")
        self.image_optimization_method.setReadOnly(True)
        self.image_optimization_method.setAccessibleName("Метод оптимизации PNG и TIFF")
        setup_standard_line_input(self.image_optimization_method)

        self.image_compression_method = QStackedWidget()
        self.image_compression_method.addWidget(self.combo_compression_level)
        self.image_compression_method.addWidget(self.image_optimization_method)
        self.image_compression_method.setFixedHeight(FIELD_HEIGHT)
        fields = QHBoxLayout()
        fields.setSpacing(PAGE_SECTION_SPACING)
        add_labeled_field(fields, "Сжатие изображений", self.image_compression_method).setWordWrap(False)
        image_mode_layout.addLayout(fields)

        self.combo_image_output_mode = ChoiceButtons(
            (
                ("Заменить исходные", "replace"),
                ("Рядом с исходными", "alongside"),
                ("В другую папку", "custom"),
            ),
            current=1,
        )
        self.combo_image_output_mode.currentIndexChanged.connect(self.on_image_output_mode_changed)
        add_labeled_field(
            fields,
            "Способ сохранения",
            self.combo_image_output_mode,
        ).setWordWrap(False)
        fields.setStretch(1, 1)

        self.image_output_path_widget = QWidget()
        image_output_path_layout = QHBoxLayout(self.image_output_path_widget)
        image_output_path_layout.setContentsMargins(*MARGINS_NONE)
        image_output_path_layout.setSpacing(SPACE_SM)

        self.input_image_output_path = QLineEdit()
        self.input_image_output_path.setReadOnly(True)
        self.input_image_output_path.setPlaceholderText("Выберите папку сохранения")
        setup_standard_line_input(self.input_image_output_path)
        image_output_path_layout.addWidget(self.input_image_output_path, 1)

        self.btn_select_image_output_path = IconButton("Выбрать папку")
        setup_standard_secondary_button(self.btn_select_image_output_path)
        self.btn_select_image_output_path.clicked.connect(self.select_image_output_folder)
        image_output_path_layout.addWidget(self.btn_select_image_output_path, 1)

        self.image_output_path_section = QWidget()
        image_output_section_layout = QVBoxLayout(self.image_output_path_section)
        image_output_section_layout.setContentsMargins(*MARGINS_NONE)
        image_output_section_layout.setSpacing(SPACE_SM)
        image_output_section_layout.addWidget(create_operation_label("Папка сохранения:"))
        image_output_section_layout.addWidget(self.image_output_path_widget)
        image_mode_layout.addWidget(self.image_output_path_section)
        self.on_image_output_mode_changed()
        return self.image_mode_widget

    def _create_compression_operation_page(self) -> None:
        """Создаёт страницу сжатия."""
        self.combo_compress_type = ChoiceButtons((("Изображения", "image"), ("PDF документы", "pdf")))
        self.combo_compress_type.currentIndexChanged.connect(self.on_compress_type_changed)

        self.compress_mode_stack = QStackedWidget()
        self.compress_mode_stack.setContentsMargins(*MARGINS_NONE)
        image_mode = self._create_image_compression_mode()
        self.compress_mode_stack.addWidget(image_mode)
        self.compress_mode_stack.addWidget(self._create_pdf_compression_mode())
        self.compress_mode_stack.setCurrentWidget(image_mode)
        self.compress_mode_stack.setFixedHeight(image_mode.sizeHint().height())

        self.btn_compress = IconButton("Сжать файлы")
        setup_standard_primary_button(self.btn_compress)
        self.btn_compress.clicked.connect(self.compress_files)
        self.btn_compress.setEnabled(False)

        self.compress_info_label = self._create_operation_hint_label("")
        self.compress_info_label.setWordWrap(True)
        self.compress_info_label.setVisible(False)
        self.compress_info_label.setMaximumHeight(0)

        page = CompressionPage(self.combo_compress_type, self.compress_mode_stack)
        page.options_layout.addWidget(self.compress_info_label)
        page.options_reflowed.connect(self.operations_stack.fit_pages, Qt.ConnectionType.QueuedConnection)
        self._add_operations_page(page, "Сжатие")
        self.on_compress_type_changed(self.combo_compress_type.currentIndex())

    def _add_operations_page(self, page: QWidget, label: str) -> None:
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
