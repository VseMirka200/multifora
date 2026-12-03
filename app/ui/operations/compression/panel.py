from PySide6.QtCore import Qt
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

from app.ui.operations.layout import add_labeled_field
from app.ui.ribbon import ResponsiveRibbonPage
from app.ui.theme.control_styles import (
    CHECKBOX_SIZE,
    CONTROL_HEIGHT,
    FIELD_HEIGHT,
    MARGINS_NONE,
    PAGE_SECTION_SPACING,
    SPACE_NONE,
    SPACE_SM,
)
from app.ui.widgets.buttons import IconButton, setup_standard_primary_button
from app.ui.widgets.fields import ChoiceButtons, setup_clickable_checkbox_label, setup_standard_line_input
from app.ui.widgets.output_folder import OutputFolderField


class CompressionPage(ResponsiveRibbonPage):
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

    def _fit_options(self):
        needed = (
            self.type_field.sizeHint().width()
            + self.row.spacing()
            + self.mode_stack.currentWidget().minimumSizeHint().width()
        )
        self._set_options_direction(self.options_layout.contentsRect().width() >= needed)


class CompressionPanelMixin:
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
        add_labeled_field(
            fields,
            "Способ сохранения",
            self.combo_image_output_mode,
        ).setWordWrap(False)
        fields.setStretch(1, 1)

        self.image_output_path_section = OutputFolderField(self.combo_image_output_mode, expand_button=True)
        self.input_image_output_path = self.image_output_path_section.path_input
        self.btn_select_image_output_path = self.image_output_path_section.browse_button
        self.btn_select_image_output_path.clicked.connect(self.select_image_output_folder)
        self.image_output_path_section.changed.connect(self.on_image_output_mode_changed)
        image_mode_layout.addWidget(self.image_output_path_section)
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

        page = CompressionPage(self.combo_compress_type, self.compress_mode_stack)
        self._add_operations_page(page, "Сжатие")
        self.on_compress_type_changed(self.combo_compress_type.currentIndex())
