"""Панель параметров конвертации и сигналы действий пользователя."""

from PySide6.QtCore import Signal

from app.ui.operations.conversion.formats import CONVERSION_CATEGORIES
from app.ui.operations.layout import add_labeled_field, add_vertical_divider
from app.ui.widgets.buttons import IconButton, setup_standard_primary_button
from app.ui.widgets.fields import MenuLikeComboBox, setup_standard_dropdown
from app.ui.widgets.output_folder import OUTPUT_MODE_LABEL, OutputFolderField
from app.ui.window.ribbon import RibbonPage


class ConversionPanel(RibbonPage):
    """Показывает форматы и способ сохранения и передаёт изменения главному окну."""

    category_changed = Signal()
    source_changed = Signal()
    target_changed = Signal()
    output_mode_changed = Signal()
    output_folder_requested = Signal()
    conversion_requested = Signal()

    def __init__(self):
        super().__init__("convert", with_card=True)

        self.convert_file_type_combo = MenuLikeComboBox()
        self.convert_file_type_combo.addItems(["Выберите тип", *CONVERSION_CATEGORIES])
        setup_standard_dropdown(self.convert_file_type_combo)
        self.convert_file_type_combo.currentIndexChanged.connect(self.category_changed)
        add_labeled_field(self.row, "Тип файла", self.convert_file_type_combo).setWordWrap(False)
        add_vertical_divider(self.row)

        self.from_convert_combo = MenuLikeComboBox(placeholder_text="Выберите формат")
        self.from_convert_combo.setEnabled(False)
        setup_standard_dropdown(self.from_convert_combo)
        self.from_convert_combo.currentIndexChanged.connect(self.source_changed)
        add_labeled_field(self.row, "Исходный формат", self.from_convert_combo).setWordWrap(False)

        self.to_convert_combo = MenuLikeComboBox(placeholder_text="Выберите формат")
        setup_standard_dropdown(self.to_convert_combo)
        self.to_convert_combo.currentIndexChanged.connect(self.target_changed)
        self.to_convert_combo.setEnabled(False)
        add_labeled_field(self.row, "Целевой формат", self.to_convert_combo).setWordWrap(False)
        add_vertical_divider(self.row)

        self.output_folder = OutputFolderField(
            ("ask", "alongside", "source_subfolder", "custom"),
            default_mode="ask",
            top_spacing=self.options_layout.spacing(),
        )
        self.combo_conversion_output_mode = self.output_folder.mode_selector
        add_labeled_field(
            self.row,
            OUTPUT_MODE_LABEL,
            self.combo_conversion_output_mode,
        ).setWordWrap(False)
        for index, stretch in enumerate((1, 0, 1, 1, 0, 1)):
            self.row.setStretch(index, stretch)

        self.options_layout.setSpacing(0)
        self.output_folder.changed.connect(self.output_mode_changed)
        self.output_folder.browse_button.clicked.connect(self.output_folder_requested)
        self.options_layout.addWidget(self.output_folder)

        self.btn_convert = IconButton("Конвертировать", self)
        setup_standard_primary_button(self.btn_convert, expand=True)
        self.btn_convert.clicked.connect(self.conversion_requested)
        self.btn_convert.setEnabled(False)
