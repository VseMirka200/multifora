"""Панель параметров конвертации и сигналы действий пользователя."""

from PySide6.QtCore import Signal
from PySide6.QtWidgets import QHBoxLayout, QLabel, QLineEdit, QVBoxLayout, QWidget

from app.ui.conversion_formats import CONVERSION_CATEGORIES
from app.ui.operation_layout import add_labeled_field, create_operation_label
from app.ui.ribbon import RibbonPage
from app.ui.ui_styles import MARGINS_NONE, SPACE_SM
from app.ui.widgets.buttons import IconButton, setup_standard_primary_button, setup_standard_secondary_button
from app.ui.widgets.fields import ChoiceButtons, MenuLikeComboBox, setup_standard_dropdown, setup_standard_line_input


class ConversionPanel(RibbonPage):
    """Владеет элементами управления конвертацией и их сигналами Qt."""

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
        add_labeled_field(self.row, "Тип файла", self.convert_file_type_combo)

        self.from_convert_combo = MenuLikeComboBox(placeholder_text="Выберите формат")
        self.from_convert_combo.setEnabled(False)
        setup_standard_dropdown(self.from_convert_combo)
        self.from_convert_combo.currentIndexChanged.connect(self.source_changed)
        add_labeled_field(self.row, "Исходный формат", self.from_convert_combo)

        self.to_convert_combo = MenuLikeComboBox(placeholder_text="Выберите формат")
        setup_standard_dropdown(self.to_convert_combo)
        self.to_convert_combo.currentIndexChanged.connect(self.target_changed)
        self.to_convert_combo.setEnabled(False)
        add_labeled_field(self.row, "Целевой формат", self.to_convert_combo)

        self.combo_conversion_output_mode = ChoiceButtons(
            (
                ("Спрашивать каждый раз", "ask"),
                ("Рядом с исходниками", "alongside"),
                ("В «Конвертированные»", "source_subfolder"),
                ("В отдельную папку", "custom"),
            )
        )
        self.combo_conversion_output_mode.currentIndexChanged.connect(self.output_mode_changed)
        add_labeled_field(
            self.options_layout,
            "Способ сохранения",
            self.combo_conversion_output_mode,
        )

        self.conversion_output_path_widget = QWidget()
        conversion_output_path_layout = QHBoxLayout(self.conversion_output_path_widget)
        conversion_output_path_layout.setContentsMargins(*MARGINS_NONE)
        conversion_output_path_layout.setSpacing(SPACE_SM)

        self.input_conversion_output_path = QLineEdit()
        self.input_conversion_output_path.setReadOnly(True)
        self.input_conversion_output_path.setPlaceholderText("Выберите папку сохранения")
        setup_standard_line_input(self.input_conversion_output_path)
        conversion_output_path_layout.addWidget(self.input_conversion_output_path, 1)

        self.btn_select_conversion_output_folder = IconButton("Выбрать папку")
        setup_standard_secondary_button(self.btn_select_conversion_output_folder, expand=False)
        self.btn_select_conversion_output_folder.clicked.connect(self.output_folder_requested)
        conversion_output_path_layout.addWidget(self.btn_select_conversion_output_folder)

        self.conversion_output_path_section = QWidget()
        conversion_output_section_layout = QVBoxLayout(self.conversion_output_path_section)
        conversion_output_section_layout.setContentsMargins(*MARGINS_NONE)
        conversion_output_section_layout.setSpacing(SPACE_SM)
        conversion_output_section_layout.addWidget(create_operation_label("Папка сохранения:"))
        conversion_output_section_layout.addWidget(self.conversion_output_path_widget)
        self.options_layout.addWidget(self.conversion_output_path_section)
        self.engine_hint = QLabel()
        self.engine_hint.setObjectName("page_description")
        self.engine_hint.setWordWrap(True)
        self.engine_hint.hide()
        self.options_layout.addWidget(self.engine_hint)

        self.btn_convert = IconButton("Конвертировать", self)
        setup_standard_primary_button(self.btn_convert, expand=True)
        self.btn_convert.clicked.connect(self.conversion_requested)
        self.btn_convert.setEnabled(False)
