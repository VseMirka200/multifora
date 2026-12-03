import os

from PySide6.QtWidgets import QMessageBox

from app.infrastructure.filesystem import compressed_name


class CompressionPreviewMixin:
    def refresh_compression_preview(self, show_empty_warning=False):
        """Обновляет предпросмотр имени файла для режима сжатия."""
        if not getattr(self, "files", None):
            self._set_preview_names_to_original()
            self._refresh_list_preview()
            if show_empty_warning:
                QMessageBox.warning(self, "Ошибка", "Добавьте файлы для сжатия")
            return

        compress_type_combo = getattr(self, "combo_compress_type", None)
        if compress_type_combo is None:
            self._set_preview_names_to_original()
            self._refresh_list_preview()
            return

        compress_type = compress_type_combo.currentData()
        output_folder = ""
        if compress_type == "image":
            mode = self._image_output_mode()
            replace_source = mode == "replace"
            if mode == "custom":
                output_folder = self._image_output_path() or "Выберите папку сохранения"
        else:
            replace_source = self.checkbox_replace_pdf.isChecked()

        self._set_preview_folder_header(self._SOURCE_FOLDER_HEADER)

        active_ids = {id(item) for item in self._compression_files(self._get_operation_file_items(files_only=True))}
        for file_item in self.files:
            preview = self.list_files.model().preview_for(file_item)
            preview.preview_name = file_item.name
            preview.preview_folder = str(
                getattr(file_item, "folder", "") or os.path.dirname(str(getattr(file_item, "path", "")))
            )
            if replace_source or id(file_item) not in active_ids or not getattr(file_item, "is_file", False):
                continue

            extension = os.path.splitext(file_item.name)[1].lower()
            preview.preview_name = compressed_name(file_item.name, extension)
            if output_folder:
                preview.preview_folder = output_folder

        self._refresh_list_preview()
