import os

from PySide6.QtWidgets import QMessageBox

from app.infrastructure.filesystem import conversion_directory, converted_name
from app.ui.operations.conversion.formats import suffix_for_format


class ConversionPreviewMixin:
    def _build_conversion_preview_name(self, file_name: str, to_format: str) -> str:
        return converted_name(file_name, suffix_for_format(to_format))

    def _conversion_preview_folder(self, file_item) -> str:
        """Возвращает папку, в которой появится результат конвертации."""
        source_folder = str(getattr(file_item, "folder", "") or os.path.dirname(str(getattr(file_item, "path", ""))))
        destination = self.conversion_output_path_section
        if destination.mode == "ask":
            return "Будет выбрана при запуске"
        if destination.mode == "custom" and not destination.path:
            return "Выберите папку сохранения"
        return conversion_directory(source_folder, destination.mode, destination.path)

    def refresh_conversion_preview(self, show_empty_warning=False, *, compatible_files=None):
        """Обновляет предпросмотр целевого имени/формата для конвертации."""
        if not getattr(self, "files", None):
            self._set_preview_names_to_original()
            self._refresh_list_preview()
            if show_empty_warning:
                QMessageBox.warning(self, "Ошибка", "Добавьте файлы для конвертации")
            return

        from_combo = getattr(self, "from_convert_combo", None)
        to_combo = getattr(self, "to_convert_combo", None)
        type_combo = getattr(self, "convert_file_type_combo", None)
        if from_combo is None or to_combo is None:
            self._set_preview_names_to_original()
            self._refresh_list_preview()
            return

        from_format = from_combo.currentText()
        to_format = to_combo.currentText()
        category_label = ""
        if type_combo is not None:
            try:
                category_label = str(type_combo.currentText() or "").strip()
            except Exception:
                category_label = ""
        from_idx = from_combo.currentIndex() if hasattr(from_combo, "currentIndex") else 0
        to_idx = to_combo.currentIndex() if hasattr(to_combo, "currentIndex") else 0
        type_idx = type_combo.currentIndex() if type_combo is not None and hasattr(type_combo, "currentIndex") else 0

        if from_idx < 0 or to_idx < 0 or (type_combo is not None and type_idx <= 0):
            self._set_preview_names_to_original()
            self._refresh_list_preview()
            return

        self._set_preview_folder_header(self._SOURCE_FOLDER_HEADER)

        active_files = compatible_files
        if active_files is None:
            active_files = self._collect_compatible_conversion_files(category_label, from_format, to_format)
        active_ids = {id(item) for item in active_files}
        for file_item in self.files:
            preview = self.list_files.model().preview_for(file_item)
            preview.preview_name = file_item.name
            preview.conversion_target_format = ""
            preview.preview_folder = str(
                getattr(file_item, "folder", "") or os.path.dirname(str(getattr(file_item, "path", "")))
            )
            if id(file_item) not in active_ids:
                continue
            preview.conversion_target_format = str(to_format).strip().upper()
            preview.preview_name = self._build_conversion_preview_name(file_item.name, to_format)
            preview.preview_folder = self._conversion_preview_folder(file_item)

        self._refresh_list_preview()
