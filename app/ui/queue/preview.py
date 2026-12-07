import os

from app.domain.file_models import file_item_parent_folder
from app.ui.operations.compression.preview import CompressionPreviewMixin
from app.ui.operations.conversion.preview import ConversionPreviewMixin
from app.ui.operations.rename.preview import RenamePreviewMixin
from app.ui.queue.selection import operation_file_items


class FileListPreviewMixin(ConversionPreviewMixin, CompressionPreviewMixin, RenamePreviewMixin):
    """Обновляет представление очереди для активной операции без записи на диск."""

    _SOURCE_FOLDER_HEADER = "Исходная папка"

    def _set_preview_folder_header(self, text: str) -> None:
        file_list = getattr(self, "list_files", None)
        model = file_list.model() if file_list is not None else None
        setter = getattr(model, "set_folder_header", None)
        if callable(setter):
            setter(text)

    def _preview_operation_items(self):
        resolver = getattr(self, "_get_operation_file_items", None)
        return resolver() if callable(resolver) else operation_file_items(self.files)

    def _set_preview_names_to_original(self):
        for file_item in getattr(self, "files", []) or []:
            preview = self.list_files.model().preview_for(file_item)
            preview.rename_status = ""
            preview.rename_status_tone = ""
            preview.preview_name = file_item.name
            preview.conversion_target_format = ""
            preview.preview_folder = file_item_parent_folder(file_item)
        self._set_preview_folder_header(self._SOURCE_FOLDER_HEADER)

    def _refresh_list_preview(self):
        if hasattr(self, "list_files") and self.list_files is not None:
            self.list_files.refresh()
        if callable(getattr(self, "refresh_preview_panel", None)):
            self.refresh_preview_panel()
        if callable(getattr(self, "_sync_queue_operation_summary", None)):
            self._sync_queue_operation_summary()

    def _active_operation_id(self) -> str:
        """Возвращает текущую операцию, в том числе при открытой панели настроек или справки."""
        tab_bar = getattr(self, "operations_tab_bar", None)
        if tab_bar is None:
            return ""
        index = tab_bar.currentIndex()
        if index in (getattr(self, "_settings_tab_index", None), getattr(self, "_help_tab_index", None)):
            index = self.operations_stack.currentIndex()
        if index < 0:
            return ""
        return str(tab_bar.tabData(index) or "")

    def sync_file_preview_columns(self) -> None:
        """Показывает нужные для текущей операции имена и размеры."""
        file_list = getattr(self, "list_files", None)
        if file_list is None:
            return
        model = file_list.model()
        operation = self._active_operation_id()
        size_setter = getattr(model, "set_compression_sizes_visible", None)
        if callable(size_setter):
            size_setter(operation == "compress")
        format_setter = getattr(model, "set_conversion_formats_visible", None)
        if callable(format_setter):
            format_setter(operation == "convert")
        if hasattr(model, "COLUMN_ORDER"):
            model.set_merge_order_visible(operation == "merge")
            file_list.setColumnHidden(model.COLUMN_ORDER, not model.merge_order_visible)
        new_name_column = getattr(model, "COLUMN_NEW_NAME", None)
        if new_name_column is None:
            return
        should_hide = operation != "rename"
        if file_list.isColumnHidden(new_name_column) != should_hide:
            file_list.setColumnHidden(new_name_column, should_hide)
        status_column = getattr(model, "COLUMN_STATUS", None)
        if status_column is not None and file_list.isColumnHidden(status_column) != should_hide:
            file_list.setColumnHidden(status_column, should_hide)
            if model.rowCount():
                file_list._resize_columns_to_contents()

    def refresh_active_file_preview(self):
        """Вызывает предпросмотр нужной операции по её внутреннему имени."""
        operation = self._active_operation_id()
        self.sync_file_preview_columns()
        if operation == "rename":
            self.refresh_rename_preview(show_empty_warning=False)
        elif operation == "convert":
            self.refresh_conversion_preview(show_empty_warning=False)
        elif operation == "compress":
            self.refresh_compression_preview(show_empty_warning=False)
        else:
            self._set_preview_names_to_original()
            self._refresh_list_preview()

    def _remove_missing_files_from_queue(self) -> bool:
        """Исключает пропавшие файлы, если очередь сейчас не используется фоновой операцией."""
        is_running = getattr(self, "_operation_is_running", None)
        if callable(is_running) and is_running():
            return False

        remaining_files = [
            file_item
            for file_item in self.files
            if not getattr(file_item, "is_file", False) or os.path.isfile(getattr(file_item, "path", ""))
        ]
        if len(remaining_files) == len(self.files):
            return False

        self.files = remaining_files
        return True

    def refresh_queue_paths(self) -> None:
        """Синхронизирует очередь с текущим состоянием файловой системы."""
        if self._active_operation_id() == "merge":
            # Панель сообщает об исчезнувших исходниках, сохраняя состав пакета.
            self._update_merge_button_state()
            return
        if self._remove_missing_files_from_queue():
            self.update_file_list()
            self.update_file_info()

    def update_file_list(self):
        """Пересобирает видимую очередь с учётом фильтров и выбранной операции."""
        update_formats = getattr(self, "update_converter_from_format", None)
        if callable(update_formats):
            update_formats()
        if not self.files:
            self.list_files.clear()
            if callable(getattr(self, "on_file_selection_changed", None)):
                self.on_file_selection_changed()
                return
            if callable(getattr(self, "update_convert_button_state", None)):
                self.update_convert_button_state()
            if callable(getattr(self, "_update_compress_button", None)):
                self._update_compress_button()
            if callable(getattr(self, "_update_merge_button_state", None)):
                self._update_merge_button_state()
            return

        filtered_files = self._get_filtered_files() if hasattr(self, "_get_filtered_files") else self.files
        if self.list_files.model().files() != filtered_files:
            self.list_files.set_files(filtered_files)
        elif not filtered_files:
            update_drop_zone = getattr(self, "_update_drop_zone_controls", None)
            if callable(update_drop_zone):
                update_drop_zone()
        if callable(getattr(self, "on_file_selection_changed", None)):
            self.on_file_selection_changed()
            return
        if callable(getattr(self, "_auto_select_compress_type", None)):
            self._auto_select_compress_type()
        if callable(getattr(self, "_update_merge_button_state", None)):
            self._update_merge_button_state()
