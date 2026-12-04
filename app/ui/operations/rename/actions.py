import os
from datetime import date

from PySide6.QtCore import QTimer
from PySide6.QtWidgets import (
    QComboBox,
    QLineEdit,
    QSpinBox,
)

import app.domain.rename_templates as rt
from app.infrastructure.rename_metadata import rename_metadata
from app.ui.widgets.fields import refresh_standard_field_styles


class TemplateApplyMixin:
    """Применяет одно и то же правило в предпросмотре и при переименовании."""
    def on_template_selected(self, template_name):
        """Заменяет поля параметров после выбора правила и обновляет предпросмотр."""
        self.current_template = template_name
        self._loaded_template_name = None

        self.clear_template_params_container()
        self.template_numbering_mode_field.setVisible(template_name == "Нумерация")

        builders = {
            "Добавить текст": self.create_add_text_params,
            "Удалить символы": self.create_remove_chars_params,
            "Удалить определенный текст": self.create_remove_text_params,
            "Заменить текст другим": self.create_replace_text_params,
            "Изменить регистр": self.create_case_params,
            "Нумерация": self.create_numbering_params,
            "Дата в начале названия": self.create_date_original_params,
            rt.CUSTOM_RENAME_RULE: self.create_custom_template_params,
        }
        if builder := builders.get(template_name):
            builder()

        for field in self.template_params_widget.findChildren(QLineEdit):
            if field.property("renameTemplateField"):
                field.setTextMargins(5, 0, 5, 0)

        self.template_params_widget.setVisible(True)
        self.template_params_divider.setVisible(builder is not None)
        self._apply_template_params_theme()
        QTimer.singleShot(0, self.operations_stack, self.operations_stack.fit_pages)
        self._connect_template_param_preview_signals()
        if callable(getattr(self, "attach_action_logging", None)):
            self.attach_action_logging(self.template_params_widget)
        self.refresh_rename_preview()
        if callable(getattr(self, "_schedule_settings_save", None)):
            self._schedule_settings_save()

    def apply_template_logic(self):
        """Обновляет будущие имена в очереди по текущим параметрам правила."""
        self._rename_template_error = ""
        rule = self.current_template
        data = self.get_current_template_data()
        self._set_preview_names_to_original()
        if data is None:
            return

        today = date.today()
        custom = None
        if rule == rt.CUSTOM_RENAME_RULE:
            try:
                custom = rt.parse_custom_template(data["template"])
            except ValueError as error:
                self._rename_template_error = str(error)
                return

        model = self.list_files.model()
        for offset, file_item in enumerate(self._preview_operation_items()):
            if custom is None:
                new_name = rt.render_standard_name(rule, file_item.name, data, offset, today)
            else:
                stem, extension = os.path.splitext(file_item.name) if file_item.is_file else (file_item.name, "")
                metadata = rename_metadata(file_item.path, custom.metadata_fields, is_file=file_item.is_file)
                try:
                    number = custom.start + offset * custom.step
                    new_name = custom.render(stem, extension, number, today.isoformat(), metadata)
                except ValueError as error:
                    self._rename_template_error = f"{file_item.name}: {error}"
                    self._set_preview_names_to_original()
                    return
            model.preview_for(file_item).preview_name = new_name

        self.status_bar.showMessage(f"Применено правило: {rule}")

    def _connect_template_param_preview_signals(self):
        """Подключает автопредпросмотр для динамических параметров шаблона."""
        container = getattr(self, "template_params_widget", None)
        if container is None:
            return

        for field in container.findChildren(QLineEdit):
            field.textChanged.connect(lambda _value, self=self: self.refresh_rename_preview())
            field.textChanged.connect(lambda _value, self=self: self._schedule_settings_save())
        for field in container.findChildren(QSpinBox):
            field.valueChanged.connect(lambda _value, self=self: self.refresh_rename_preview())
            field.valueChanged.connect(lambda _value, self=self: self._schedule_settings_save())
        for field in container.findChildren(QComboBox):
            field.currentIndexChanged.connect(lambda _value, self=self: self.refresh_rename_preview())
            field.currentIndexChanged.connect(lambda _value, self=self: self._schedule_settings_save())

    def _apply_template_params_theme(self):
        """Применяет текущую тему к динамически созданным полям шаблона."""
        refresh_standard_field_styles(self.template_params_widget)
