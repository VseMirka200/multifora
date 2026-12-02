from PySide6.QtWidgets import (
    QHBoxLayout,
    QLineEdit,
    QSpinBox,
    QVBoxLayout,
    QWidget,
)

from app.ui.ui_helpers import create_param_block, create_spin_param_block
from app.ui.ui_styles import MARGINS_NONE, SPACE_MD, SPACE_SM
from app.ui.widgets.buttons import IconButton
from app.ui.widgets.fields import ChoiceButtons, setup_standard_line_input, setup_standard_spin_input
from app.ui.widgets.menus import StandardPopupMenu

_TEMPLATE_FIELD_GROUPS = (
    (
        ("Исходное имя", "{name}", "rename"),
        ("Имя строчными", "{name:lower}", "rename"),
        ("Имя прописными", "{name:upper}", "rename"),
        ("Имя с заглавных букв", "{name:title}", "rename"),
        ("Расширение без точки", "{ext}", "document"),
        ("Имя родительской папки", "{parent}", "choose-folder"),
        ("Размер файла в байтах", "{size}", "details"),
    ),
    (
        ("Порядковый номер", "{num:03d,start=1,step=1}", "number"),
        ("Номер без ведущих нулей", "{num:1d}", "number"),
    ),
    (
        ("Текущая дата", "{date}", "calendar"),
        ("Текущая дата ГГГГММДД", "{date:compact}", "calendar"),
        ("Текущая дата ДД-ММ-ГГГГ", "{date:dmy}", "calendar"),
        ("Дата создания", "{created}", "calendar"),
        ("Дата изменения", "{modified}", "calendar"),
    ),
    (
        ("Дата съёмки (EXIF)", "{exif_date}", "camera"),
        ("Ширина изображения", "{width}", "width"),
        ("Высота изображения", "{height}", "height"),
    ),
)


class TemplateParamsTextMixin:
    # Настраивает текстовые части имени: замену, префикс, суффикс и расширение.
    def create_custom_template_params(self):
        container = QWidget()
        layout = QVBoxLayout(container)
        layout.setContentsMargins(*MARGINS_NONE)
        layout.setSpacing(SPACE_SM)

        field = self.template_custom = QLineEdit("фото_{num:03d}_{date}_{name}")
        field.setAccessibleName("Маска имени")
        field.setPlaceholderText("Например, фото_{num:03d}_{name}")
        field.setProperty("renameTemplateField", True)
        setup_standard_line_input(field)
        layout.addWidget(create_param_block("Маска имени", field))

        insert = IconButton("Вставить поле")
        menu = StandardPopupMenu(insert)
        for index, group in enumerate(_TEMPLATE_FIELD_GROUPS):
            if index:
                menu.addSeparator()
            for label, token, icon in group:
                action = menu.add_command(f"{label} · {token}", icon_name=icon)
                action.triggered.connect(lambda _checked=False, value=token: self._insert_template_field(field, value))
        insert.setMenu(menu)
        layout.addLayout(self._create_template_actions(insert))
        self.template_params_layout.addWidget(container)

    @staticmethod
    def _insert_template_field(field: QLineEdit, token: str) -> None:
        field.insert(token)
        field.setFocus()

    def _create_text_position_selector(self, start_label: str, end_label: str) -> ChoiceButtons:
        selector = ChoiceButtons(
            ((start_label, "start"), (end_label, "end")),
            accessible_name="Позиция",
            spacing=SPACE_MD,
        )
        selector.currentIndexChanged.connect(lambda _: self.refresh_rename_preview())
        selector.currentIndexChanged.connect(self._schedule_settings_save)
        return selector

    def create_add_text_params(self):
        container = QWidget()
        layout = QHBoxLayout(container)
        layout.setContentsMargins(*MARGINS_NONE)
        layout.setSpacing(SPACE_MD)

        self.template_add_position = self._create_text_position_selector("В начало", "В конец")
        layout.addWidget(create_param_block("Позиция", self.template_add_position), 1)

        self.template_add_text = QLineEdit("префикс_")
        self.template_add_text.setPlaceholderText("Текст")
        self.template_add_text.setAccessibleName("Добавляемый текст")
        self.template_add_text.setProperty("renameTemplateField", True)
        setup_standard_line_input(self.template_add_text)
        layout.addWidget(create_param_block("Текст", self.template_add_text), 2)
        self.template_params_layout.addWidget(container)

    def create_remove_chars_params(self):
        container = QWidget()
        layout = QHBoxLayout(container)
        layout.setContentsMargins(*MARGINS_NONE)
        layout.setSpacing(SPACE_MD)

        self.template_remove_position = self._create_text_position_selector("С начала", "С конца")
        layout.addWidget(create_param_block("Позиция", self.template_remove_position), 1)

        self.template_remove_count = QSpinBox()
        self.template_remove_count.setRange(1, 100)
        self.template_remove_count.setAccessibleName("Количество символов")
        setup_standard_spin_input(self.template_remove_count)
        layout.addWidget(create_spin_param_block("Символов", self.template_remove_count), 2)
        self.template_params_layout.addWidget(container)

    def create_remove_text_params(self):
        """Создает параметры для удаления текста."""
        self.template_remove_text = QLineEdit()
        self.template_remove_text.setPlaceholderText("Текст")
        self.template_remove_text.setProperty("renameTemplateField", True)
        setup_standard_line_input(self.template_remove_text)
        container = create_param_block("Удалить текст:", self.template_remove_text)
        self.template_params_layout.addWidget(container)

    def create_replace_text_params(self):
        """Создает параметры для замены текста."""
        container = QWidget()
        layout = QHBoxLayout(container)
        layout.setSpacing(SPACE_MD)
        layout.setContentsMargins(*MARGINS_NONE)

        self.template_find = QLineEdit()
        self.template_find.setPlaceholderText("старый текст")
        self.template_find.setProperty("renameTemplateField", True)
        setup_standard_line_input(self.template_find)
        layout.addWidget(create_param_block("Что заменить:", self.template_find))

        self.template_replace = QLineEdit()
        self.template_replace.setPlaceholderText("новый текст")
        self.template_replace.setProperty("renameTemplateField", True)
        setup_standard_line_input(self.template_replace)
        layout.addWidget(create_param_block("На что заменить:", self.template_replace))

        self.template_params_layout.addWidget(container)

    def create_case_params(self):
        """Создаёт выбор преобразования регистра имени файла."""
        self.template_case_mode = ChoiceButtons(
            (
                ("нижний", "lower"),
                ("ВЕРХНИЙ", "upper"),
                ("Каждое Слово", "title"),
                ("С заглавной", "sentence"),
                ("иНВЕРСИЯ", "swap"),
            ),
            accessible_name="Преобразование регистра",
            spacing=SPACE_MD,
        )
        self.template_case_mode.currentIndexChanged.connect(lambda _: self.refresh_rename_preview())
        self.template_case_mode.currentIndexChanged.connect(self._schedule_settings_save)
        self.template_params_layout.addWidget(create_param_block("Преобразование:", self.template_case_mode))
