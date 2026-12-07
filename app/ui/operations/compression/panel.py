from PySide6.QtCore import Qt
from PySide6.QtWidgets import (
    QHBoxLayout,
    QLineEdit,
    QSizePolicy,
    QStackedWidget,
    QWidget,
)

from app.ui.operations.layout import add_labeled_field, add_vertical_divider
from app.ui.theme.control_styles import (
    FIELD_HEIGHT,
    MARGINS_NONE,
    PAGE_SECTION_SPACING,
    SPACE_SM,
)
from app.ui.widgets.buttons import IconButton, setup_standard_primary_button
from app.ui.widgets.fields import ChoiceButtons, setup_standard_line_input
from app.ui.widgets.output_folder import OUTPUT_MODE_LABEL, OutputFolderField
from app.ui.window.ribbon import RibbonPage


class CompressionPage(RibbonPage):
    def __init__(self, file_type: ChoiceButtons, mode_stack: QStackedWidget):
        super().__init__("compress", with_card=True)
        add_labeled_field(self.row, "Тип файлов", file_type).setWordWrap(False)
        add_vertical_divider(self.row)
        mode_stack.setSizePolicy(QSizePolicy.Policy.Ignored, QSizePolicy.Policy.Fixed)
        self.row.addWidget(mode_stack, 1, Qt.AlignmentFlag.AlignTop)
        self.row.itemAt(0).setAlignment(Qt.AlignmentFlag.AlignTop)
        self.options_layout.setSpacing(0)


class CompressionPanelMixin:
    def _create_compression_mode(self, method_label: str, method: QWidget) -> tuple[QWidget, OutputFolderField]:
        page = QWidget()
        options = QHBoxLayout(page)
        options.setContentsMargins(*MARGINS_NONE)
        options.setSpacing(PAGE_SECTION_SPACING)
        add_labeled_field(options, method_label, method, stretch=3).setWordWrap(False)
        add_vertical_divider(options)

        output_folder = OutputFolderField(
            ("replace", "alongside", "custom"), default_mode="alongside", top_spacing=SPACE_SM
        )
        add_labeled_field(options, OUTPUT_MODE_LABEL, output_folder.mode_selector, stretch=2).setWordWrap(False)
        output_folder.height_changed.connect(self.operations_stack.fit_pages, Qt.ConnectionType.QueuedConnection)
        output_folder.browse_button.clicked.connect(lambda: self.select_compression_output_folder(output_folder))
        return page, output_folder

    def _create_pdf_compression_mode(self) -> QWidget:
        """Показывает способы сжатия PDF и поясняет каждый вариант при наведении."""
        self.combo_pdf_method = ChoiceButtons(
            (("Авто", "auto"), ("Максимум", "max"), ("Качество", "quality"), ("Оптимизация", "optimize")),
            elide_text=True,
        )
        self.combo_pdf_method.set_choice_tooltip("auto", "Авто (рекомендуется)")
        self.combo_pdf_method.set_choice_tooltip("max", "Максимальное сжатие")
        self.combo_pdf_method.set_choice_tooltip("quality", "Сохранить качество")
        self.combo_pdf_method.set_choice_tooltip("optimize", "Только оптимизация")
        self.combo_pdf_method.currentIndexChanged.connect(self._refresh_compression_preview_if_available)
        self.pdf_mode_widget, self.pdf_output_path_section = self._create_compression_mode(
            "Метод сжатия PDF", self.combo_pdf_method
        )
        self.pdf_output_path_section.changed.connect(self.on_compression_output_changed)
        return self.pdf_mode_widget

    def _create_image_compression_mode(self) -> QWidget:
        """Показывает настройки качества для JPEG и WebP или авторежим для PNG и TIFF."""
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
        self.combo_compress_type.set_choice_tooltip("image", "Изображения: JPG, PNG, WebP и TIFF")
        self.combo_compress_type.currentIndexChanged.connect(self.on_compress_type_changed)

        self.compress_mode_stack = QStackedWidget()
        self.compress_mode_stack.setContentsMargins(*MARGINS_NONE)
        image_mode = self._create_image_compression_mode()
        self.compress_mode_stack.addWidget(image_mode)
        self.compress_mode_stack.addWidget(self._create_pdf_compression_mode())
        self.compress_mode_stack.setCurrentWidget(image_mode)

        self.btn_compress = IconButton("Сжать файлы")
        setup_standard_primary_button(self.btn_compress)
        self.btn_compress.clicked.connect(self.compress_files)
        self.btn_compress.setEnabled(False)

        page = CompressionPage(self.combo_compress_type, self.compress_mode_stack)
        # Поле папки стоит под всем рядом и открывается на всю ширину карточки.
        page.options_layout.addWidget(self.image_output_path_section)
        page.options_layout.addWidget(self.pdf_output_path_section)
        self._add_operations_page(page, "Сжатие")
        self.on_compress_type_changed(self.combo_compress_type.currentIndex())
