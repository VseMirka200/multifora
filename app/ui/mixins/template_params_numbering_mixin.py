from PySide6.QtWidgets import (
    QFrame,
    QGridLayout,
    QLabel,
    QLineEdit,
    QSpinBox,
    QVBoxLayout,
    QWidget,
)

from app.ui.qt_utils import signals_blocked
from app.ui.ui_helpers import create_param_block
from app.ui.ui_styles import (
    MARGINS_NONE,
    SPACE_MD,
    SPACE_SM,
)
from app.ui.widgets.fields import (
    ChoiceButtons,
    setup_standard_form_label,
    setup_standard_line_input,
    setup_standard_spin_input,
)


class TemplateParamsNumberingMixin:
    # Собирает параметры нумерации, чтобы порядок файлов учитывался в новых именах.
    def _set_numbering_mode_visibility(self):
        mode = self.get_numbering_mode()
        for mode_name, field_name, fields_name in (
            ("Простая нумерация", "template_separator_field", "template_num_simple_widget"),
            ("Нумерация с префиксом", "template_prefix_field", "template_num_prefix_widget"),
            ("Нумерация с датой", "template_date_field", "template_num_date_widget"),
        ):
            for name in (field_name, fields_name):
                widget = getattr(self, name, None)
                if widget is not None:
                    widget.setVisible(mode == mode_name)

    def _on_numbering_mode_changed(self, _index: int):
        self._set_numbering_mode_visibility()
        if callable(getattr(self, "refresh_rename_preview", None)):
            self.refresh_rename_preview()
        if callable(getattr(self, "_schedule_settings_save", None)):
            self._schedule_settings_save()

    def get_numbering_mode(self) -> str:
        return self.template_numbering_mode_field.currentData()

    def set_numbering_mode(self, mode_text: str):
        field = self.template_numbering_mode_field
        index = field.findData(str(mode_text or "").strip())
        with signals_blocked(field):
            field.setCurrentIndex(max(0, index))
        self._set_numbering_mode_visibility()

    def _create_numbering_fields(self, *fields: tuple[str, QWidget]) -> QWidget:
        container = QWidget()
        layout = QGridLayout(container)
        layout.setSpacing(SPACE_SM)
        layout.setHorizontalSpacing(SPACE_MD)
        layout.setContentsMargins(*MARGINS_NONE)
        for column, (text, field) in enumerate(fields):
            label = setup_standard_form_label(QLabel(text))
            label.setBuddy(field)
            if isinstance(field, QSpinBox):
                field.setProperty("renameTemplateField", True)
            layout.addWidget(label, 0, column)
            layout.addWidget(field, 1, column)
        return container

    def create_numbering_mode_field(self) -> ChoiceButtons:
        field = ChoiceButtons(
            (
                ("Простая", "Простая нумерация"),
                ("С префиксом", "Нумерация с префиксом"),
                ("С датой", "Нумерация с датой"),
            ),
            accessible_name="Режим нумерации",
            spacing=SPACE_MD,
        )
        field.hide()
        field.currentIndexChanged.connect(self._on_numbering_mode_changed)
        return field

    def create_numbering_params(self):
        """Создаёт поля выбранного режима нумерации."""
        container = QFrame()
        container.setObjectName("template_numbering_card")
        layout = QVBoxLayout(container)
        layout.setSpacing(SPACE_SM)
        layout.setContentsMargins(*MARGINS_NONE)

        self.template_prefix_text = QLineEdit("фото_")
        self.template_prefix_text.setProperty("renameTemplateField", True)
        self.template_prefix_text.setAccessibleName("Префикс")
        setup_standard_line_input(self.template_prefix_text)
        self.template_prefix_field = create_param_block("Префикс:", self.template_prefix_text)
        layout.addWidget(self.template_prefix_field)

        self.template_num_start = QSpinBox()
        self.template_num_start.setMinimum(1)
        self.template_num_start.setMaximum(9999)
        self.template_num_start.setValue(1)
        setup_standard_spin_input(self.template_num_start)

        self.template_num_step = QSpinBox()
        self.template_num_step.setMinimum(1)
        self.template_num_step.setMaximum(100)
        self.template_num_step.setValue(1)
        setup_standard_spin_input(self.template_num_step)

        self.template_num_digits = QSpinBox()
        self.template_num_digits.setMinimum(1)
        self.template_num_digits.setMaximum(6)
        self.template_num_digits.setValue(3)
        setup_standard_spin_input(self.template_num_digits)

        self.template_num_sep = QLineEdit()
        self.template_num_sep.setText("_")
        self.template_num_sep.setMaxLength(5)
        self.template_num_sep.setToolTip("Разделитель")
        self.template_num_sep.setAccessibleName("Разделитель")
        self.template_num_sep.setProperty("renameTemplateField", True)
        setup_standard_line_input(self.template_num_sep)
        self.template_separator_field = create_param_block("Разделитель:", self.template_num_sep)
        layout.addWidget(self.template_separator_field)
        self.template_num_simple_widget = self._create_numbering_fields(
            ("Начало", self.template_num_start),
            ("Шаг", self.template_num_step),
            ("Цифры", self.template_num_digits),
        )

        self.template_prefix_start = QSpinBox()
        self.template_prefix_start.setRange(1, 9999)
        self.template_prefix_start.setValue(1)
        setup_standard_spin_input(self.template_prefix_start)

        self.template_prefix_step = QSpinBox()
        self.template_prefix_step.setRange(1, 100)
        self.template_prefix_step.setValue(1)
        setup_standard_spin_input(self.template_prefix_step)

        self.template_prefix_digits = QSpinBox()
        self.template_prefix_digits.setRange(1, 6)
        self.template_prefix_digits.setValue(3)
        setup_standard_spin_input(self.template_prefix_digits)
        self.template_num_prefix_widget = self._create_numbering_fields(
            ("Начало", self.template_prefix_start),
            ("Шаг", self.template_prefix_step),
            ("Цифры", self.template_prefix_digits),
        )

        self.template_date_format = ChoiceButtons(
            (
                ("2024-01-15", "2024-01-15"),
                ("15-01-2024", "15-01-2024"),
            ),
            accessible_name="Формат даты",
            spacing=SPACE_MD,
        )
        self.template_date_format.currentIndexChanged.connect(self._on_numbering_mode_changed)
        self.template_date_field = create_param_block("Формат даты:", self.template_date_format)
        layout.addWidget(self.template_date_field)

        self.template_date_start = QSpinBox()
        self.template_date_start.setRange(1, 9999)
        self.template_date_start.setValue(1)
        setup_standard_spin_input(self.template_date_start)

        self.template_date_step = QSpinBox()
        self.template_date_step.setRange(1, 100)
        self.template_date_step.setValue(1)
        setup_standard_spin_input(self.template_date_step)

        self.template_date_digits = QSpinBox()
        self.template_date_digits.setRange(1, 6)
        self.template_date_digits.setValue(3)
        setup_standard_spin_input(self.template_date_digits)
        self.template_num_date_widget = self._create_numbering_fields(
            ("Начало", self.template_date_start),
            ("Шаг", self.template_date_step),
            ("Цифры", self.template_date_digits),
        )

        layout.addWidget(self.template_num_simple_widget, 1)
        layout.addWidget(self.template_num_prefix_widget, 1)
        layout.addWidget(self.template_num_date_widget, 1)

        self.set_numbering_mode("Простая нумерация")

        self.template_params_layout.addWidget(container)

    def create_date_original_params(self):
        """Создает параметры для даты + оригинальное название."""
        container = QWidget()
        layout = QVBoxLayout(container)
        layout.setSpacing(SPACE_SM)
        layout.setContentsMargins(*MARGINS_NONE)

        self.template_original_date_format = ChoiceButtons(
            (
                ("2024-01-15_название", "2024-01-15_название"),
                ("15-01-2024_название", "15-01-2024_название"),
            ),
            accessible_name="Дата в начале названия",
            spacing=SPACE_MD,
        )
        self.template_original_date_format.currentIndexChanged.connect(lambda _: self.refresh_rename_preview())
        self.template_original_date_format.currentIndexChanged.connect(self._schedule_settings_save)
        layout.addWidget(create_param_block("Дата в начале:", self.template_original_date_format))
        self.template_params_layout.addWidget(container)
