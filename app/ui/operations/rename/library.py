"""Сохранение и управление библиотекой шаблонов переименования."""

from datetime import datetime

from PySide6.QtCore import Qt
from PySide6.QtWidgets import (
    QDialog,
    QFileDialog,
    QHBoxLayout,
    QListWidget,
    QListWidgetItem,
    QMessageBox,
    QPushButton,
    QSizePolicy,
    QVBoxLayout,
)

from app.domain.rename_templates import (
    CUSTOM_RENAME_RULE,
    RENAME_RULES,
    SavedRenameTemplate,
    normalize_saved_templates,
    parse_custom_template,
)
from app.infrastructure.settings_storage import read_settings, write_settings
from app.ui.theme.control_styles import DIALOG_MARGINS, SPACE_MD, SPACE_SM
from app.ui.widgets.buttons import IconButton, setup_standard_primary_button, setup_standard_secondary_button
from app.ui.widgets.dialogs import get_russian_text_input, set_dialog_button_shortcut, setup_standard_dialog
from app.ui.widgets.message_boxes import show_app_confirmation


class TemplateLibraryMixin:
    def _create_template_actions(self, insert: IconButton) -> QHBoxLayout:
        layout = QHBoxLayout()
        layout.setSpacing(SPACE_SM)
        self.btn_save_template = IconButton("Сохранить")
        self.btn_save_template.setAccessibleName("Сохранить текущее правило как шаблон")
        self.btn_save_template.clicked.connect(self.save_current_template)
        self.btn_manage_templates = IconButton("Шаблоны")
        self.btn_manage_templates.clicked.connect(self.show_template_manager)
        for button, icon in (
            (self.btn_save_template, "save"),
            (self.btn_manage_templates, "queue"),
            (insert, "add-file"),
        ):
            setup_standard_secondary_button(button, icon_name=icon)
            button.setSizePolicy(QSizePolicy.Policy.MinimumExpanding, QSizePolicy.Policy.Fixed)
            layout.addWidget(button, 1)
        return layout

    def _commit_templates(self, templates: dict[str, SavedRenameTemplate]) -> bool:
        previous = self.custom_templates
        self.custom_templates = templates
        if self.save_settings(force=True):
            return True
        self.custom_templates = previous
        QMessageBox.warning(self, "Шаблоны", "Не удалось записать шаблоны в настройки.")
        return False

    def _matching_template_name(self, name: str) -> str | None:
        key = name.strip().casefold()
        return next((stored for stored in self.custom_templates if stored.strip().casefold() == key), None)

    def save_current_template(self) -> None:
        data = self.get_current_template_data()
        if self.current_template not in RENAME_RULES or not data:
            return
        if self.current_template == CUSTOM_RENAME_RULE:
            try:
                parse_custom_template(data["template"])
            except ValueError as error:
                QMessageBox.warning(self, "Шаблоны", str(error))
                return
        active = getattr(self, "_loaded_template_name", None)
        name, accepted = get_russian_text_input(
            self,
            title="Сохранить шаблон",
            label="Имя шаблона",
            text=active or f"Мой шаблон {len(self.custom_templates) + 1}",
        )
        name = name.strip()
        if not accepted or not name:
            return
        existing = self._matching_template_name(name)
        if existing is not None and not show_app_confirmation(
            self,
            "Сохранить шаблон",
            f"Обновить шаблон «{existing}»?",
            yes_text="Обновить",
            no_text="Отмена",
        ):
            return
        target = existing if existing is not None else name
        created = self.custom_templates.get(target, {}).get("created", datetime.now().isoformat(timespec="seconds"))
        template: SavedRenameTemplate = {"type": self.current_template, "data": data, "created": created}
        templates = {**self.custom_templates, target: template}
        if self._commit_templates(templates):
            self._loaded_template_name = target
            self.status_bar.showMessage(f"Сохранён шаблон «{target}»", 4000)

    def load_template(self, name: str) -> bool:
        template = self.custom_templates.get(name)
        if template is None or template["type"] not in RENAME_RULES:
            return False
        self.restore_template_session_state({"selected_template": template["type"], "template_data": template["data"]})
        self._loaded_template_name = name
        self._schedule_settings_save()
        self.status_bar.showMessage(f"Применён шаблон «{name}»", 4000)
        return True

    def show_template_manager(self) -> None:
        dialog = QDialog(self)
        setup_standard_dialog(dialog, title="Пользовательские шаблоны", width=560, height=330)
        layout = QVBoxLayout(dialog)
        layout.setContentsMargins(*DIALOG_MARGINS)
        layout.setSpacing(SPACE_MD)
        listing = QListWidget()
        listing.setTextElideMode(Qt.TextElideMode.ElideNone)
        listing.setAccessibleName("Сохранённые шаблоны")
        layout.addWidget(listing, 1)

        apply = QPushButton("Применить")
        rename = QPushButton("Переименовать")
        delete = QPushButton("Удалить")
        import_button = QPushButton("Импорт JSON")
        export_button = QPushButton("Экспорт JSON")
        close = QPushButton("Закрыть")
        for buttons in (
            ((apply, "Enter"), (rename, "R"), (delete, "Del")),
            ((import_button, "I"), (export_button, "E"), (close, "Esc")),
        ):
            row = QHBoxLayout()
            row.setSpacing(SPACE_SM)
            for button, key in buttons:
                set_dialog_button_shortcut(button, key)
                setup_standard_primary_button(button) if button is apply else setup_standard_secondary_button(button)
                row.addWidget(button, 1)
            layout.addLayout(row)
        apply.setDefault(True)

        def selected() -> str | None:
            item = listing.currentItem()
            return item.data(Qt.ItemDataRole.UserRole) if item else None

        def update_buttons() -> None:
            template = self.custom_templates.get(selected())
            apply.setEnabled(template is not None and template["type"] in RENAME_RULES)
            rename.setEnabled(template is not None)
            delete.setEnabled(template is not None)
            export_button.setEnabled(bool(self.custom_templates))

        def refresh(name: str | None = None) -> None:
            listing.clear()
            for key, template in self.custom_templates.items():
                rule = template["type"]
                label = key if rule in RENAME_RULES else f"{key} · устаревшее правило"
                item = QListWidgetItem(label)
                item.setData(Qt.ItemDataRole.UserRole, key)
                item.setToolTip(rule)
                listing.addItem(item)
                if key == name:
                    listing.setCurrentItem(item)
            if listing.currentRow() < 0 and listing.count():
                listing.setCurrentRow(0)
            update_buttons()

        def apply_selected() -> None:
            if (name := selected()) is not None and self.load_template(name):
                dialog.accept()

        def rename_selected() -> None:
            if (name := selected()) is None:
                return
            new_name, accepted = get_russian_text_input(
                dialog,
                title="Переименовать шаблон",
                label="Новое имя",
                text=name,
            )
            new_name = new_name.strip()
            if not accepted or not new_name or new_name == name:
                return
            if self._matching_template_name(new_name) not in (None, name):
                QMessageBox.warning(dialog, "Шаблоны", "Шаблон с таким именем уже существует.")
                return
            templates = {new_name if key == name else key: value for key, value in self.custom_templates.items()}
            if self._commit_templates(templates):
                if getattr(self, "_loaded_template_name", None) == name:
                    self._loaded_template_name = new_name
                refresh(new_name)

        def delete_selected() -> None:
            name = selected()
            if name is None or not show_app_confirmation(
                dialog,
                "Удалить шаблон",
                f"Удалить шаблон «{name}»?",
                yes_text="Удалить",
                no_text="Отмена",
                destructive=True,
            ):
                return
            templates = self.custom_templates.copy()
            del templates[name]
            if self._commit_templates(templates):
                if getattr(self, "_loaded_template_name", None) == name:
                    self._loaded_template_name = None
                refresh()

        def import_and_refresh() -> None:
            if self.import_templates(dialog):
                refresh()

        listing.currentItemChanged.connect(update_buttons)
        listing.itemDoubleClicked.connect(apply_selected)
        apply.clicked.connect(apply_selected)
        rename.clicked.connect(rename_selected)
        delete.clicked.connect(delete_selected)
        import_button.clicked.connect(import_and_refresh)
        export_button.clicked.connect(lambda: self.export_templates(dialog))
        close.clicked.connect(dialog.reject)
        refresh(getattr(self, "_loaded_template_name", None))
        dialog.exec()
        dialog.deleteLater()

    def import_templates(self, parent) -> bool:
        path, _ = QFileDialog.getOpenFileName(parent, "Импорт шаблонов", "", "JSON (*.json)")
        if not path:
            return False
        try:
            imported = normalize_saved_templates(read_settings(path))
            if not imported:
                raise ValueError("В файле нет шаблонов.")
        except (OSError, ValueError) as error:
            QMessageBox.warning(parent, "Импорт шаблонов", str(error))
            return False

        templates = self.custom_templates.copy()
        keys = {name.strip().casefold() for name in templates}
        for name, template in imported.items():
            candidate, suffix = name, 2
            while candidate.strip().casefold() in keys:
                candidate = f"{name} ({suffix})"
                suffix += 1
            templates[candidate] = template
            keys.add(candidate.strip().casefold())
        return self._commit_templates(templates)

    def export_templates(self, parent) -> None:
        path, _ = QFileDialog.getSaveFileName(parent, "Экспорт шаблонов", "multifora-templates.json", "JSON (*.json)")
        if path:
            try:
                write_settings(path, self.custom_templates)
            except (OSError, ValueError) as error:
                QMessageBox.warning(parent, "Экспорт шаблонов", str(error))
