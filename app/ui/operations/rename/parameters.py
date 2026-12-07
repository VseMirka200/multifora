from PySide6.QtWidgets import QLineEdit, QMessageBox, QSpinBox

from app.domain.rename_templates import CUSTOM_RENAME_RULE, RENAME_RULES, migrate_rename_rule
from app.ui.widgets.fields import ChoiceButtons

_RULE_FIELDS = {
    "Добавить текст": {"position": ("template_add_position", "start"), "text": ("template_add_text", None)},
    "Удалить символы": {"position": ("template_remove_position", "start"), "count": ("template_remove_count", 1)},
    "Удалить определенный текст": {"remove_text": ("template_remove_text", "")},
    "Заменить текст другим": {"find": ("template_find", ""), "replace": ("template_replace", "")},
    "Изменить регистр": {"case_mode": ("template_case_mode", "lower")},
    "Дата в начале названия": {"date_format": ("template_original_date_format", 0)},
    CUSTOM_RENAME_RULE: {"template": ("template_custom", None)},
}

_NUMBERING_FIELDS = {
    "Простая нумерация": ("template_num", "separator", "template_num_sep", "_"),
    "Нумерация с префиксом": ("template_prefix", "prefix", "template_prefix_text", "фото_"),
    "Нумерация с датой": ("template_date", "date_format", "template_date_format", 0),
}


def _rule_fields(rule: str, mode: str) -> dict:
    if rule != "Нумерация" and rule not in _NUMBERING_FIELDS:
        return _RULE_FIELDS.get(rule, {})
    prefix, key, field, default = _NUMBERING_FIELDS.get(mode, _NUMBERING_FIELDS["Простая нумерация"])
    return {
        "start": (f"{prefix}_start", 1),
        "step": (f"{prefix}_step", 1),
        "digits": (f"{prefix}_digits", 3),
        key: (field, default),
    }


class TemplateParamsBaseMixin:
    def update_template_combo(self):
        """Заполняет список правил переименования."""
        self.combo_templates.clear()

        self.combo_templates.addItems(RENAME_RULES)
        metrics = self.combo_templates.menu().fontMetrics()
        self.combo_templates.setMinimumWidth(max(metrics.horizontalAdvance(name) for name in RENAME_RULES) + 64)

    def get_template_session_state(self):
        """Собирает выбранное правило и его параметры для сохранения между запусками."""
        template_name = ""
        if hasattr(self, "combo_templates") and self.combo_templates is not None:
            try:
                template_name = self.combo_templates.currentText().strip()
            except Exception:
                template_name = ""
        if not template_name:
            return {"selected_template": "", "template_data": {}}

        template_data = self.get_current_template_data() or {}
        return {
            "selected_template": template_name,
            "template_data": template_data,
        }

    def restore_template_session_state(self, state):
        """Восстанавливает выбранный шаблон и его параметры после запуска."""
        if not isinstance(state, dict):
            return

        template_name = str(state.get("selected_template") or "").strip()
        if not template_name:
            return
        if not hasattr(self, "combo_templates") or self.combo_templates is None:
            return

        template_data = state.get("template_data")
        if not isinstance(template_data, dict):
            template_data = {}

        template_name, template_data = migrate_rename_rule(template_name, template_data)
        index = self.combo_templates.findText(template_name)
        if index < 0:
            return

        self.combo_templates.setCurrentIndex(index)
        if template_data:
            self.apply_template_data(self.combo_templates.currentText(), template_data)
        if callable(getattr(self, "refresh_rename_preview", None)):
            self.refresh_rename_preview()

    def get_current_template_data(self):
        rule = self.current_template
        mode = self.get_numbering_mode() if rule == "Нумерация" else rule
        data = {"numbering_mode": mode} if rule == "Нумерация" else {}
        for key, (attribute, _default) in _rule_fields(rule, mode).items():
            field = getattr(self, attribute, None)
            if field is None:
                return None
            if key == "date_format":
                data[key] = field.currentIndex()
            elif isinstance(field, ChoiceButtons):
                data[key] = field.currentData()
            elif isinstance(field, QSpinBox):
                data[key] = field.value()
            else:
                data[key] = field.text()
        return data

    def apply_template_data(self, template_type, data):
        """Восстанавливает параметры из той же схемы, которая используется при сохранении."""
        try:
            mode = data.get("numbering_mode", template_type)
            if template_type == "Нумерация" or template_type in _NUMBERING_FIELDS:
                self.set_numbering_mode(mode)
                mode = self.get_numbering_mode()
            for key, (attribute, default) in _rule_fields(template_type, mode).items():
                field = getattr(self, attribute, None)
                if field is None:
                    continue
                value = data.get(key, default)
                if key == "date_format" and isinstance(value, int):
                    field.setCurrentIndex(value)
                elif isinstance(field, ChoiceButtons) and isinstance(value, str):
                    field.setCurrentIndex(max(0, field.findData(value)))
                elif isinstance(field, QSpinBox) and isinstance(value, int):
                    field.setValue(value)
                elif isinstance(field, QLineEdit) and isinstance(value, str):
                    field.setText(value)
        except Exception as error:
            QMessageBox.warning(self, "Ошибка", f"Не удалось восстановить параметры правила: {error}")

    def clear_template_params_container(self):
        """Убирает поля предыдущего правила, чтобы на их месте показать новые."""
        while self.template_params_layout.count():
            item = self.template_params_layout.takeAt(0)
            if widget := item.widget():
                widget.hide()
                widget.deleteLater()
            elif item.layout():
                self.clear_layout(item.layout())

    def clear_layout(self, layout):
        """Удаляет поля из разметки, в том числе из вложенных групп."""
        if layout is not None:
            while layout.count():
                item = layout.takeAt(0)
                if item.widget():
                    item.widget().deleteLater()
                elif item.layout():
                    self.clear_layout(item.layout())
                    item.layout().deleteLater()
