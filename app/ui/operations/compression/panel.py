from PySide6.QtCore import Qt
from PySide6.QtWidgets import (
    QLineEdit,
    QSizePolicy,
    QStackedWidget,
    QVBoxLayout,
    QWidget,
)

from app.ui.operations.layout import add_labeled_field
from app.ui.ribbon import ResponsiveRibbonPage
from app.ui.theme.control_styles import (
    FIELD_HEIGHT,
    MARGINS_NONE,
    SPACE_SM,
)
from app.ui.widgets.buttons import IconButton, setup_standard_primary_button
from app.ui.widgets.fields import ChoiceButtons, setup_standard_line_input
from app.ui.widgets.output_folder import OutputFolderField


class CompressionPage(ResponsiveRibbonPage):
    def __init__(self, file_type: ChoiceButtons, mode_stack: QStackedWidget):
        super().__init__("compress", with_card=True)
        self.type_field = QWidget()
        type_layout = QVBoxLayout(self.type_field)
        type_layout.setContentsMargins(*MARGINS_NONE)
        add_labeled_field(type_layout, "Тип файлов", file_type).setWordWrap(False)

        self.mode_stack = mode_stack
        mode_stack.setSizePolicy(QSizePolicy.Policy.Ignored, QSizePolicy.Policy.Minimum)
        self.row.addWidget(self.type_field, alignment=Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignTop)
        self.row.addWidget(mode_stack, 1, Qt.AlignmentFlag.AlignTop)

    def _fit_options(self):
        needed = self.type_field.sizeHint().width() + self.row.spacing() + self.mode_stack.minimumSizeHint().width()
        margins = self.options_layout.contentsMargins()
        available = self.options_layout.parentWidget().contentsRect().width() - margins.left() - margins.right()
        self._set_options_direction(available >= needed)


class CompressionPanelMixin:
    def _create_compression_mode(self, method_label: str, method: QWidget) -> tuple[QWidget, OutputFolderField]:
        page = QWidget()
        layout = QVBoxLayout(page)
        layout.setContentsMargins(*MARGINS_NONE)
        layout.setSpacing(0)
        add_labeled_field(layout, method_label, method).setWordWrap(False)
        layout.addSpacing(SPACE_SM)

        output_mode = ChoiceButtons(
            (
                ("Заменить исходные", "replace"),
                ("Рядом с исходными", "alongside"),
                ("В другую папку", "custom"),
            ),
            current=1,
        )
        add_labeled_field(layout, "Способ сохранения", output_mode).setWordWrap(False)
        output_folder = OutputFolderField(output_mode, top_spacing=SPACE_SM)
        output_folder.height_changed.connect(self._sync_compress_mode_stack_height)
        output_folder.browse_button.clicked.connect(lambda: self.select_compression_output_folder(output_folder))
        layout.addWidget(output_folder)
        return page, output_folder

    def _create_pdf_compression_mode(self) -> QWidget:
        """Создаёт набор элементов для сжатия PDF."""
        self.combo_pdf_method = ChoiceButtons(
            (
                ("Авто (рекомендуется)", "auto"),
                ("Максимальное сжатие", "max"),
                ("Сохранить качество", "quality"),
                ("Только оптимизация", "optimize"),
            )
        )
        self.combo_pdf_method.currentIndexChanged.connect(self._refresh_compression_preview_if_available)
        self.pdf_mode_widget, self.pdf_output_path_section = self._create_compression_mode(
            "Метод сжатия PDF", self.combo_pdf_method
        )
        self.pdf_output_path_section.changed.connect(self.on_compression_output_changed)
        return self.pdf_mode_widget

    def _create_image_compression_mode(self) -> QWidget:
        """Создаёт набор элементов для сжатия изображений."""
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
        self.image_mode_widget, self.image_output_path_section = self._create_compression_mode(
            "Сжатие изображений", self.image_compression_method
        )
        self.combo_image_output_mode = self.image_output_path_section.mode_selector
        self.input_image_output_path = self.image_output_path_section.path_input
        self.btn_select_image_output_path = self.image_output_path_section.browse_button
        self.image_output_path_section.changed.connect(self.on_image_output_mode_changed)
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
