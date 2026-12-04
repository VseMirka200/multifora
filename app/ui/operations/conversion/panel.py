"""Панель параметров конвертации и сигналы действий пользователя."""

from PySide6.QtCore import Signal
from PySide6.QtWidgets import QHBoxLayout, QSizePolicy, QWidget

from app.ui.operations.conversion.formats import CONVERSION_CATEGORIES
from app.ui.operations.layout import add_labeled_field
from app.ui.ribbon import ResponsiveRibbonPage
from app.ui.theme.control_styles import MARGINS_NONE
from app.ui.widgets.buttons import IconButton, setup_standard_primary_button
from app.ui.widgets.fields import ChoiceButtons, MenuLikeComboBox, setup_standard_dropdown
from app.ui.widgets.output_folder import OutputFolderField

FORMAT_FIELD_WIDTH = 150


class ConversionPanel(ResponsiveRibbonPage):
    """Владеет элементами управления конвертацией и их сигналами Qt."""

    category_changed = Signal()
    source_changed = Signal()
    target_changed = Signal()
    output_mode_changed = Signal()
    output_folder_requested = Signal()
    conversion_requested = Signal()

    def __init__(self):
        super().__init__("convert", with_card=True)

        formats = QWidget()
        # При уменьшении окна блок может освободить место до переноса способа сохранения.
        formats.setSizePolicy(QSizePolicy.Policy.Ignored, QSizePolicy.Policy.Preferred)
        self._formats_layout = QHBoxLayout(formats)
        self._formats_layout.setContentsMargins(*MARGINS_NONE)
        self._formats_layout.setSpacing(self.row.spacing())
        self.row.addWidget(formats, 1)

        # Выбранный пункт не должен менять ширину полей и переносить способ сохранения.
        self.convert_file_type_combo = MenuLikeComboBox(preferred_width=FORMAT_FIELD_WIDTH)
        self.convert_file_type_combo.addItems(["Выберите тип", *CONVERSION_CATEGORIES])
        setup_standard_dropdown(self.convert_file_type_combo)
        self.convert_file_type_combo.currentIndexChanged.connect(self.category_changed)
        add_labeled_field(self._formats_layout, "Тип файла", self.convert_file_type_combo).setWordWrap(False)

        self.from_convert_combo = MenuLikeComboBox(placeholder_text="Выберите формат", preferred_width=FORMAT_FIELD_WIDTH)
        self.from_convert_combo.setEnabled(False)
        setup_standard_dropdown(self.from_convert_combo)
        self.from_convert_combo.currentIndexChanged.connect(self.source_changed)
        add_labeled_field(self._formats_layout, "Исходный формат", self.from_convert_combo).setWordWrap(False)

        self.to_convert_combo = MenuLikeComboBox(placeholder_text="Выберите формат", preferred_width=FORMAT_FIELD_WIDTH)
        setup_standard_dropdown(self.to_convert_combo)
        self.to_convert_combo.currentIndexChanged.connect(self.target_changed)
        self.to_convert_combo.setEnabled(False)
        add_labeled_field(self._formats_layout, "Целевой формат", self.to_convert_combo).setWordWrap(False)

        self.combo_conversion_output_mode = ChoiceButtons(
            (
                ("Спрашивать", "ask"),
                ("Рядом", "alongside"),
                ("В подпапку", "source_subfolder"),
                ("Другая папка", "custom"),
            )
        )
        self.combo_conversion_output_mode.setToolTip("Для варианта «В подпапку» используется папка «Конвертированные».")
        add_labeled_field(
            self.row,
            "Способ сохранения",
            self.combo_conversion_output_mode,
        ).setWordWrap(False)

        self.output_folder = OutputFolderField(self.combo_conversion_output_mode, top_spacing=self.options_layout.spacing())
        self.options_layout.setSpacing(0)
        self.output_folder.changed.connect(self.output_mode_changed)
        self.output_folder.browse_button.clicked.connect(self.output_folder_requested)
        self.options_layout.addWidget(self.output_folder)

        self.btn_convert = IconButton("Конвертировать", self)
        setup_standard_primary_button(self.btn_convert, expand=True)
        self.btn_convert.clicked.connect(self.conversion_requested)
        self.btn_convert.setEnabled(False)

    def _fit_options(self):
        formats_width = self._formats_layout.sizeHint().width()
        saving_width = self.combo_conversion_output_mode.minimumSizeHint().width()
        margins = self.options_layout.contentsMargins()
        # При смене текста Qt может сбросить геометрию layout до следующего прохода.
        available_width = self.options_layout.parentWidget().contentsRect().width() - margins.left() - margins.right()
        fits = available_width >= formats_width + self.row.spacing() + saving_width
        if fits:
            self.row.setStretch(0, formats_width)
            self.row.setStretch(1, saving_width)
        self._set_options_direction(fits)
